use std::sync::Arc;

use clock::Clock;
use email::{AddressDigest, AddressKey, EmailAddress};
use eventsourcing::{
    AccountId, Agent, AggregateId, EventSourcingService, EventStore, ServiceError,
};
use limits::{Throttles, TriesLimit};
use projects_support::{KeepsProjects, KnownProjects, ProjectNames};
use registry::Registry;
use time::{Duration, OffsetDateTime};
use tombstones::Tombstones;
use transacting::{Transaction, Transactions};

use crate::address_link::{ADDRESS_LINK_LASTS, AddressLinkToken};
use crate::block::{
    Block, BlockCommand, BlockError, BlockEvent, BlockState, BlockedBy, BlockedFrom,
    BlockedSubject, KIND, ProjectLink,
};
use crate::catalog::{BlockCatalog, BlockSummary, KnownAccounts};
use crate::error::BlocksError;
use crate::id::BlockId;
use crate::mailing::AddressLinkMailing;

/// A block as its blocker sees it: what it keeps out, and from what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedBlock {
    pub id: BlockId,
    pub subject: ListedSubject,
    pub from: BlockedFrom,
}

/// What a block keeps out, named where its name is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListedSubject {
    Project {
        id: ProjectLink,
        name: Option<String>,
    },
    Instance,
}

/// A block asked for: made by asking, or found active already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocking {
    Made(ListedBlock),
    Found(ListedBlock),
}

/// How long a block by an address is kept once lifted, before it is forgotten whole.
pub const LIFTED_KEPT_FOR: Duration = Duration::days(90);

/// How many blocks a sweep reads at a time, each forgotten in a transaction of its own.
const SWEPT_EACH_PAGE: usize = 50;

/// What a sweep forgets the blocks of: whoever blocks, or what they keep out.
enum Swept {
    Of(BlockedBy),
    Against(BlockedSubject),
}

/// A block claimed for its key, and whether it became active now rather than being active already.
struct ActivatedBlock {
    id: BlockId,
    activated_now: bool,
}

/// What blocks keeps of its own: its events, its claims, its list, the tombstones of what died,
/// and the transactions they are written in.
pub struct BlockStores {
    pub store: Arc<dyn EventStore<BlockEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub registry: Arc<dyn Registry>,
    pub catalog: Arc<dyn BlockCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
}

/// What blocks keeps from other features' messages: the projects and the accounts there are.
pub struct Remembered {
    pub projects: ProjectParts,
    pub accounts: Arc<dyn KnownAccounts>,
}

/// What blocks keeps of the projects: how it is written, and the names it reads.
#[derive(Clone)]
pub struct ProjectParts {
    pub kept: Arc<dyn KnownProjects>,
    pub names: Arc<dyn ProjectNames>,
}

impl ProjectParts {
    /// One store of what is kept of the projects, handed over as each part blocks reads.
    pub fn of<T: KnownProjects + ProjectNames + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            names: store,
        }
    }
}

/// What decides how often an address may ask, and the key it is digested with.
pub struct Guards {
    pub throttles: Arc<dyn Throttles>,
    pub address_key: AddressKey,
}

/// The one way into blocks: an account keeps a project out, lifts its blocks and lists them;
/// an address keeps a project out by its digest, as the account's whose address it is,
/// or its own until an account signs up with it.
#[derive(Clone)]
pub struct BlocksCore {
    events: Arc<EventSourcingService<Block>>,
    store: Arc<dyn EventStore<BlockEvent>>,
    transactions: Arc<dyn Transactions>,
    registry: Arc<dyn Registry>,
    pub(crate) catalog: Arc<dyn BlockCatalog>,
    tombstones: Arc<dyn Tombstones>,
    projects: ProjectParts,
    accounts: Arc<dyn KnownAccounts>,
    pub(crate) throttles: Arc<dyn Throttles>,
    pub(crate) mailing: Option<AddressLinkMailing>,
    pub(crate) asking_address_links: TriesLimit,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) address_key: AddressKey,
}

impl BlocksCore {
    pub fn new(
        stores: BlockStores,
        remembered: Remembered,
        guards: Guards,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let BlockStores {
            store,
            transactions,
            registry,
            catalog,
            tombstones,
        } = stores;
        let Remembered { projects, accounts } = remembered;
        let Guards {
            throttles,
            address_key,
        } = guards;

        Self {
            events: Arc::new(EventSourcingService::new(store.clone(), clock.clone())),
            store,
            transactions,
            registry,
            catalog,
            tombstones,
            projects,
            accounts,
            throttles,
            mailing: None,
            asking_address_links: crate::mailing::ADDRESS_LINKS_ASKED,
            clock,
            address_key,
        }
    }

    /// Lets as many links be asked for one address free as told, before each further ask waits.
    pub fn limiting_asking_address_links(self, limit: TriesLimit) -> Self {
        Self {
            asking_address_links: limit,
            ..self
        }
    }

    /// Keeps the subject out of what is named, for the account signed in.
    /// Only a subject that is there is kept out, for a project one known here and not deleted.
    /// Blocking it again finds the block there.
    pub async fn block(
        &self,
        subject: BlockedSubject,
        from: BlockedFrom,
        agent: &Agent,
    ) -> Result<Blocking, BlocksError> {
        let by = crate::blocks::blocker_of(agent)?;
        crate::blocks::assert_blockable(&subject, from)?;
        let listed_subject = match &subject {
            BlockedSubject::Project(project) => {
                let Some(name) = self.projects.names.name_of(None, project.as_str()).await? else {
                    return Err(BlocksError::ProjectNotThere);
                };
                ListedSubject::Project {
                    id: project.clone(),
                    name: Some(name),
                }
            }
            BlockedSubject::Instance => ListedSubject::Instance,
        };
        let activated = transacting::retrying!(&*self.transactions, |transaction| {
            self.activate(transaction, &by, &subject, from, agent).await
        })?;
        let block = ListedBlock {
            id: activated.id,
            subject: listed_subject,
            from,
        };

        Ok(if activated.activated_now {
            Blocking::Made(block)
        } else {
            Blocking::Found(block)
        })
    }

    /// Lifts a block of the account signed in; anyone else's is not there for it.
    pub async fn lift(&self, block: &str, agent: &Agent) -> Result<(), BlocksError> {
        let by = crate::blocks::blocker_of(agent)?;

        self.lift_block_of(block, &by, agent).await
    }

    /// The token of a link to what an address blocks, lasting a day from now.
    pub fn address_link_token_for(&self, address: &EmailAddress) -> AddressLinkToken {
        AddressLinkToken::for_address(
            address,
            &self.address_key,
            self.clock.now() + ADDRESS_LINK_LASTS,
        )
    }

    /// The active blocks of the address a link's token stands for, each named where it is known.
    /// A link run out, cut short, or made with another key leads nowhere.
    pub async fn blocks_of_address(&self, token: &str) -> Result<Vec<ListedBlock>, BlocksError> {
        let by = self.blocker_at(None, &self.address_behind(token)?).await?;

        self.listed_blocks_of(&by).await
    }

    /// Lifts a block of the address a link's token stands for, as the system does for an address;
    /// anyone else's is not there for it, and a link run out leads nowhere.
    pub async fn lift_for_address(&self, token: &str, block: &str) -> Result<(), BlocksError> {
        let by = self.blocker_at(None, &self.address_behind(token)?).await?;

        self.lift_block_of(block, &by, &Agent::System).await
    }

    /// Who blocks for an address: the account it is the address of, or else the address itself, by its digest.
    pub(crate) async fn blocker_at(
        &self,
        within: Option<&mut Transaction>,
        address: &AddressDigest,
    ) -> Result<BlockedBy, BlocksError> {
        Ok(match self.accounts.account_at(within, address).await? {
            Some(account) => BlockedBy::Account(account),
            None => BlockedBy::Address(address.clone()),
        })
    }

    /// The address a link's token was made for, by its digest, while the link lasts.
    fn address_behind(&self, token: &str) -> Result<AddressDigest, BlocksError> {
        AddressLinkToken::presented(token)
            .digest_at(&self.address_key, self.clock.now())
            .ok_or(BlocksError::LinkNowhere)
    }

    /// Lifts a block of whoever blocks, acting as the agent given; anyone else's is not there.
    pub(crate) async fn lift_block_of(
        &self,
        block: &str,
        by: &BlockedBy,
        agent: &Agent,
    ) -> Result<(), BlocksError> {
        let id: BlockId = block.parse().map_err(|_| BlocksError::BlockNotThere)?;

        transacting::retrying!(&*self.transactions, |transaction| {
            let aggregate = AggregateId::from(&id);
            let standing = self
                .events
                .latest_if_any(Some(&mut *transaction), &aggregate)
                .await?
                .ok_or(BlocksError::BlockNotThere)?;
            self.assert_blocked_by(&standing.state, by)?;
            self.events
                .execute_at(transaction, &aggregate, None, BlockCommand::Lift, agent)
                .await?;
            self.catalog.forget(transaction, &id).await?;
            if let BlockedBy::Address(_) = by {
                self.catalog
                    .remember_lifted(transaction, &id, self.clock.now())
                    .await?;
            }

            Ok(())
        })
    }

    /// Refuses a block that someone else made, as it is not there for them.
    fn assert_blocked_by(&self, block: &Block, by: &BlockedBy) -> Result<(), BlocksError> {
        if block.by() != by {
            return Err(BlocksError::BlockNotThere);
        }

        Ok(())
    }

    /// Forgets whole the blocks by an address lifted `LIFTED_KEPT_FOR` ago or longer, at most `at_most` of them:
    /// their events, their claims and their rows, as nobody can lift or name them any more.
    /// A block blocked again since is left as it is. Tells how many were looked at.
    pub async fn forget_old_lifted_blocks(&self, at_most: usize) -> Result<usize, BlocksError> {
        let due = self
            .catalog
            .lifted_before(self.clock.now() - LIFTED_KEPT_FOR, at_most)
            .await?;
        for block in &due {
            transacting::retrying!(&*self.transactions, |transaction| {
                let aggregate = AggregateId::from(block);
                let still_lifted = self
                    .events
                    .latest_if_any(Some(&mut *transaction), &aggregate)
                    .await?
                    .is_some_and(|standing| standing.state.state() == BlockState::Lifted);
                if still_lifted {
                    self.forget_within(transaction, block).await?;
                    self.store
                        .forget(transaction, &aggregate, KIND)
                        .await
                        .map_err(ServiceError::<BlockError>::Store)?;
                }
                self.catalog.forget_lifted(transaction, block).await?;

                Ok::<_, BlocksError>(())
            })?;
        }

        Ok(due.len())
    }

    /// Blocks the subject from what is named for an address, known by its digest alone,
    /// as the system does once the address asked.
    /// Only a subject that is there is blocked, for a project one known here and not deleted:
    /// asked for one deleted, nothing is blocked, and for one not known yet, it is refused, to be tried again.
    /// Asked again, the block is found active.
    pub async fn block_for_address(
        &self,
        within: Option<&mut Transaction>,
        address: &AddressDigest,
        subject: BlockedSubject,
        from: BlockedFrom,
    ) -> Result<(), BlocksError> {
        crate::blocks::assert_blockable(&subject, from)?;

        transacting::joining!(&*self.transactions, within, |transaction| {
            if let BlockedSubject::Project(project) = &subject
                && self
                    .projects
                    .names
                    .name_of(Some(&mut *transaction), project.as_str())
                    .await?
                    .is_none()
            {
                return if self
                    .projects
                    .kept
                    .is_deleted(Some(&mut *transaction), project.as_str())
                    .await?
                {
                    Ok(())
                } else {
                    Err(BlocksError::ProjectNotKnownYet)
                };
            }
            let by = self.blocker_at(Some(&mut *transaction), address).await?;
            self.activate(transaction, &by, &subject, from, &Agent::System)
                .await?;

            Ok(())
        })
    }

    /// Remembers an account's address, by its digest, as the account signs up with it,
    /// so whatever the address blocks from now on is the account's, while it is the only one known there.
    /// What the address blocked before is then handed to the account.
    /// An account deleted already is not remembered, and nothing is handed to it.
    pub async fn remember_account_address(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        address: &AddressDigest,
    ) -> Result<(), BlocksError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.accounts
                .remember(transaction, account, address)
                .await?;
            self.hand_address_blocks(transaction, address).await
        })
    }

    /// Forgets an account's address, as the account is heard deleted at `at`, leaving a tombstone,
    /// so a sign-up heard late does not bring it back; its blocks are swept apart.
    /// An account that signed up with the same address meanwhile is then the only one known there,
    /// and what the address blocked is handed to it.
    pub async fn forget_account_address(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), BlocksError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            let Some(address) = self.accounts.forget(transaction, account, at).await? else {
                return Ok(());
            };
            self.hand_address_blocks(transaction, &address).await
        })
    }

    /// Makes what the address blocks the own of the only account known at it,
    /// found active where the account has it already, the address's forgotten.
    /// With no account known there, or two, the address keeps its blocks.
    async fn hand_address_blocks(
        &self,
        transaction: &mut Transaction,
        address: &AddressDigest,
    ) -> Result<(), BlocksError> {
        let Some(account) = self
            .accounts
            .account_at(Some(&mut *transaction), address)
            .await?
        else {
            return Ok(());
        };
        let to = BlockedBy::Account(account);
        let handed = self
            .catalog
            .of(
                Some(&mut *transaction),
                &BlockedBy::Address(address.clone()),
            )
            .await?;
        for block in &handed {
            self.activate(transaction, &to, &block.subject, block.from, &Agent::System)
                .await?;
            self.forget_within(transaction, &block.id).await?;
        }

        Ok(())
    }

    /// The active blocks of the account signed in, each named where it is known.
    pub async fn blocks_of(&self, agent: &Agent) -> Result<Vec<ListedBlock>, BlocksError> {
        let by = crate::blocks::blocker_of(agent)?;

        self.listed_blocks_of(&by).await
    }

    async fn listed_blocks_of(&self, by: &BlockedBy) -> Result<Vec<ListedBlock>, BlocksError> {
        let summaries = self.catalog.of(None, by).await?;
        let projects: Vec<&str> = summaries
            .iter()
            .filter_map(|summary| match &summary.subject {
                BlockedSubject::Project(project) => Some(project.as_str()),
                BlockedSubject::Instance => None,
            })
            .collect();
        let names = self.projects.names.names_of(None, &projects).await?;

        Ok(summaries
            .into_iter()
            .map(|summary| ListedBlock {
                id: summary.id,
                subject: match summary.subject {
                    BlockedSubject::Project(project) => ListedSubject::Project {
                        name: names.get(project.as_str()).cloned(),
                        id: project,
                    },
                    BlockedSubject::Instance => ListedSubject::Instance,
                },
                from: summary.from,
            })
            .collect())
    }

    /// Forgets at most `at_most` tombstones laid before `before`, telling how many.
    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, BlocksError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            Ok(self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?)
        })
    }

    /// Forgets every block keeping out a subject that is gone, such as a project heard deleted, page by page.
    /// A block forgotten already counts as done, so sweeping again is harmless.
    pub async fn sweep_subject(&self, subject: &BlockedSubject) -> Result<(), BlocksError> {
        self.sweep(Swept::Against(subject.clone())).await
    }

    /// Forgets every block of a blocker that is gone, such as an account heard deleted, page by page.
    /// A block forgotten already counts as done, so sweeping again is harmless.
    pub async fn sweep_blocker(&self, by: &BlockedBy) -> Result<(), BlocksError> {
        self.sweep(Swept::Of(by.clone())).await
    }

    async fn sweep(&self, swept: Swept) -> Result<(), BlocksError> {
        let mut after = None;
        loop {
            let page = match &swept {
                Swept::Of(by) => {
                    self.catalog
                        .of_after(by, after.as_ref(), SWEPT_EACH_PAGE)
                        .await?
                }
                Swept::Against(subject) => {
                    self.catalog
                        .against_after(subject, after.as_ref(), SWEPT_EACH_PAGE)
                        .await?
                }
            };
            for summary in &page {
                self.forget_as_the_system(&summary.id).await?;
            }
            let Some(last) = page.last().filter(|_| page.len() == SWEPT_EACH_PAGE) else {
                return Ok(());
            };
            after = Some(last.id);
        }
    }

    /// Forgets a block for good, as the system does once its blocker or its subject is gone.
    async fn forget_as_the_system(&self, block: &BlockId) -> Result<(), BlocksError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            self.forget_within(transaction, block).await
        })
    }

    /// Forgets a block for good within the transaction, as the system; one forgotten already counts as done.
    /// Its claim goes with it, as its key names who blocked, so the same may be blocked anew.
    async fn forget_within(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), BlocksError> {
        let aggregate = AggregateId::from(block);
        let forgetting = self
            .events
            .execute_at(
                transaction,
                &aggregate,
                None,
                BlockCommand::Forget,
                &Agent::System,
            )
            .await;
        match forgetting {
            Ok(_) | Err(ServiceError::Refused(BlockError::Forgotten)) => {}
            Err(failure) => return Err(failure.into()),
        }
        let forgotten = self
            .events
            .latest(Some(&mut *transaction), &aggregate)
            .await?
            .state;
        self.registry
            .release(
                transaction,
                KIND.as_str(),
                &crate::blocks::key_of(forgotten.by(), forgotten.subject(), forgotten.from()),
                &block.to_string(),
            )
            .await?;
        self.catalog.forget(transaction, block).await?;
        self.catalog.forget_lifted(transaction, block).await?;

        Ok(())
    }

    /// Claims the block for its key and makes it active, unless it is already.
    /// Tells its id, and whether it became active now.
    async fn activate(
        &self,
        transaction: &mut Transaction,
        by: &BlockedBy,
        subject: &BlockedSubject,
        from: BlockedFrom,
        agent: &Agent,
    ) -> Result<ActivatedBlock, BlocksError> {
        let mine = BlockId::generate(self.clock.now());
        let key = crate::blocks::key_of(by, subject, from);
        let held: BlockId = self
            .registry
            .claim(transaction, KIND.as_str(), &key, &mine.to_string())
            .await?
            .parse()?;
        let aggregate = AggregateId::from(&held);
        let command = BlockCommand::Block {
            by: by.clone(),
            subject: subject.clone(),
            from,
        };
        if held == mine {
            self.events
                .begin(transaction, &aggregate, command, agent)
                .await?;
        } else {
            if self
                .events
                .latest(Some(&mut *transaction), &aggregate)
                .await?
                .state
                .is_active()
            {
                return Ok(ActivatedBlock {
                    id: held,
                    activated_now: false,
                });
            }
            self.events
                .execute_at(transaction, &aggregate, None, command, agent)
                .await?;
        }
        let summary = BlockSummary {
            id: held,
            by: by.clone(),
            subject: subject.clone(),
            from,
        };
        self.catalog.remember(transaction, &summary).await?;
        self.catalog.forget_lifted(transaction, &held).await?;

        Ok(ActivatedBlock {
            id: held,
            activated_now: true,
        })
    }
}

/// Refuses what makes no sense to block: a project only from inviting, the instance only from mailing.
fn assert_blockable(subject: &BlockedSubject, from: BlockedFrom) -> Result<(), BlocksError> {
    match (subject, from) {
        (BlockedSubject::Project(_), BlockedFrom::Inviting)
        | (BlockedSubject::Instance, BlockedFrom::Mailing) => Ok(()),
        (BlockedSubject::Project(_), BlockedFrom::Mailing)
        | (BlockedSubject::Instance, BlockedFrom::Inviting) => Err(BlocksError::NotBlockable),
    }
}

/// Who blocks for the agent: only an account signed in.
fn blocker_of(agent: &Agent) -> Result<BlockedBy, BlocksError> {
    match agent {
        Agent::Account(account) => Ok(BlockedBy::Account(account.clone())),
        Agent::Local | Agent::System | Agent::Guest(_) => Err(BlocksError::NoAccount),
    }
}

/// The key one block is claimed by: who keeps what out of what.
fn key_of(by: &BlockedBy, subject: &BlockedSubject, from: BlockedFrom) -> String {
    let by = match by {
        BlockedBy::Account(account) => format!("account:{}", account.as_str()),
        BlockedBy::Address(digest) => format!("address:{}", digest.as_str()),
    };
    let subject = match subject {
        BlockedSubject::Project(project) => format!("project:{project}"),
        BlockedSubject::Instance => "instance".to_owned(),
    };
    let from = match from {
        BlockedFrom::Inviting => "inviting",
        BlockedFrom::Mailing => "mailing",
    };

    format!("{by} {subject} {from}")
}

/// The names projects go by let an account keep out only a project there is, and name it in the list.
impl KeepsProjects for BlocksCore {
    type Refused = BlocksError;

    fn kept_projects(&self) -> &dyn KnownProjects {
        &*self.projects.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}
