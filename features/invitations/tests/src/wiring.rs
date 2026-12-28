use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use access::{AccessAuthorizer, AccessError, HearsAccess, InMemoryAccess, KnownAccess, Role};
use acting::Acting;
use async_trait::async_trait;
use authorizing::{AllowingEverything, Authorizer};
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, InMemoryEventStore, Version};
use inbox::{InMemoryInbox, Inboxed, KeptHandler};
use invitations_catalog::{InMemoryInvitationCatalog, InMemoryKnownBlocks, InMemoryTokenKeys};
use invitations_contract::{ISSUED, InvitationEventDTO};
use invitations_core::{
    AccountParts, Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, Guards,
    InMemoryAccountPeople, InMemoryKnownProjects, InvitationEvent, InvitationStores,
    InvitationToken, InvitationsCore, KnownBlocks, ProjectParts, Remembered,
};
use messaging::{FakePublisher, Listener, Message};
use outbox::{InMemoryOutbox, Outbox};
use throttling::InMemoryThrottles;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transacting::{InMemoryTransactions, Transaction, Transactions};

pub const ORIGIN: &str = "https://weaveling.example.com";

pub struct Wired {
    pub invitations: InvitationsCore,
    pub store: Arc<InMemoryEventStore<InvitationEvent>>,
    pub catalog: Arc<InMemoryInvitationCatalog>,
    pub blocks: Arc<InMemoryKnownBlocks>,
    pub accounts: Arc<InMemoryAccountPeople>,
    pub projects: Arc<InMemoryKnownProjects>,
    pub tombstones: InMemoryTombstones,
    pub clock: Arc<FixedClock>,
    pub outbox: Arc<InMemoryOutbox>,
    pub published: Arc<FakePublisher>,
    pub keys: Arc<InMemoryTokenKeys>,
    pub events: Arc<InMemoryOutbox>,
    pub told: Arc<FakePublisher>,
    pub access: Arc<Unreliable>,
    versions: AtomicU64,
}

/// Who may do what, stored in memory.
/// It can be made unreachable.
#[derive(Default)]
pub struct Unreliable {
    kept: InMemoryAccess,
    down: AtomicBool,
}

impl Unreliable {
    pub fn go_down(&self) {
        self.down.store(true, Ordering::SeqCst);
    }

    fn reachable(&self) -> Result<(), AccessError> {
        if self.down.load(Ordering::SeqCst) {
            Err(AccessError::Backend("the list is down".into()))
        } else {
            Ok(())
        }
    }
}

#[async_trait]
impl KnownAccess for Unreliable {
    async fn remember_role(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_role(transaction, project, account, version, role, at)
            .await
    }

    async fn remember_disbanded(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_disbanded(transaction, project, version, at)
            .await
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_trash(transaction, project, version, in_the_trash)
            .await
    }

    async fn remember_operator(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        operator: bool,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_operator(transaction, account, version, operator, at)
            .await
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccessError> {
        self.kept
            .forget_tombstones_laid_before(transaction, before, at_most)
            .await
    }

    async fn role_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Role>, AccessError> {
        self.reachable()?;
        self.kept.role_of(within, project, account).await
    }

    async fn membership_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError> {
        self.reachable()?;
        self.kept
            .membership_version_of(within, project, account)
            .await
    }

    async fn leaving_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError> {
        self.reachable()?;
        self.kept.leaving_version_of(within, project, account).await
    }

    async fn is_in_the_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError> {
        self.reachable()?;
        self.kept.is_in_the_trash(within, project).await
    }

    async fn is_heard_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError> {
        self.reachable()?;
        self.kept.is_heard_of(within, project).await
    }

    async fn projects_of(&self, account: &AccountId) -> Result<Vec<String>, AccessError> {
        self.reachable()?;
        self.kept.projects_of(account).await
    }

    async fn trash_owned_by(&self, account: &AccountId) -> Result<Vec<String>, AccessError> {
        self.reachable()?;
        self.kept.trash_owned_by(account).await
    }

    async fn share_a_project(
        &self,
        one: &AccountId,
        other: &AccountId,
    ) -> Result<bool, AccessError> {
        self.reachable()?;
        self.kept.share_a_project(one, other).await
    }

    async fn operates(&self, account: &AccountId) -> Result<bool, AccessError> {
        self.reachable()?;
        self.kept.operates(account).await
    }

    async fn owners_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError> {
        self.reachable()?;
        self.kept.owners_of(project).await
    }

    async fn members_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError> {
        self.reachable()?;
        self.kept.members_of(project).await
    }
}

pub fn a_workbench() -> Wired {
    a_workbench_with(false)
}

/// A workbench with accounts.
/// Who may do what follows what the feature heard from the members feature, or what was given by `give`.
pub fn a_workbench_with_accounts() -> Wired {
    a_workbench_with(true)
}

fn a_workbench_with(with_accounts: bool) -> Wired {
    let clock = Arc::new(FixedClock::new(clock::at(1_700_000_000)));
    let told = Arc::new(FakePublisher::default());
    let events = Arc::new(InMemoryOutbox::new(told.clone(), clock.clone()));
    let store = Arc::new(InMemoryEventStore::enqueuing_to(
        events.clone(),
        invitations_messaging::message_for,
    ));
    let keys = Arc::new(InMemoryTokenKeys::new());
    let tombstones = InMemoryTombstones::new();
    let catalog = Arc::new(InMemoryInvitationCatalog::new(tombstones.clone()));
    let blocks = Arc::new(InMemoryKnownBlocks::new(tombstones.clone()));
    let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let published = Arc::new(FakePublisher::default());
    let outbox = Arc::new(InMemoryOutbox::new(published.clone(), clock.clone()));
    let access = Arc::new(Unreliable::default());
    let kept = AccessAuthorizer::new(access.clone());
    let authorizer: Arc<dyn Authorizer> = if with_accounts {
        Arc::new(kept.clone())
    } else {
        Arc::new(AllowingEverything)
    };

    let invitations = InvitationsCore::new(
        InvitationStores {
            store: store.clone(),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: catalog.clone(),
            keys: keys.clone(),
            tombstones: Arc::new(tombstones.clone()),
        },
        Remembered {
            blocks: blocks.clone(),
            access: kept,
            accounts: AccountParts::of(accounts.clone()),
            projects: ProjectParts::of(projects.clone()),
        },
        Guards {
            authorizer,
            throttles: Arc::new(InMemoryThrottles::default()),
        },
        clock.clone(),
    );

    Wired {
        invitations,
        store,
        catalog,
        blocks,
        accounts,
        projects,
        tombstones,
        clock,
        outbox,
        published,
        keys,
        events,
        told,
        access,
        versions: AtomicU64::new(0),
    }
}

pub fn inboxed<H: KeptHandler>(handler: H) -> Inboxed<H> {
    inboxed_in(handler, InMemoryTransactions::new())
}

pub fn inboxed_in<H: KeptHandler>(handler: H, hearings: InMemoryTransactions) -> Inboxed<H> {
    Inboxed::new(
        handler,
        Arc::new(hearings),
        Arc::new(InMemoryInbox::new(Arc::new(FixedClock::new(clock::at(
            1_700_000_000,
        ))))),
    )
}

pub fn an_operator() -> Acting {
    Acting {
        agent: Agent::Account("account_grace".into()),
        operator: true,
    }
}

pub fn no_operator() -> Acting {
    Acting {
        agent: Agent::Account("account_ada".into()),
        operator: false,
    }
}

impl Wired {
    /// The account blocking the project from inviting it, as the blocks feature would report it.
    pub async fn blocks_inviting(&self, account: &str, project: &str) {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning should succeed");
        self.blocks
            .remember_blocked(
                &mut transaction,
                &BlockLink::from(format!("block_{account}_{project}").as_str()),
                &Block {
                    by: BlockedBy::Account(AccountId::from(account)),
                    subject: BlockedSubject::Project(project.to_owned()),
                    from: BlockedFrom::Inviting,
                },
                Version::of(1),
            )
            .await
            .expect("remembering the block should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");
    }

    /// Gives an account a role in a project, or takes the role away with none, as the members feature would report it.
    pub async fn give(&self, project: &str, account: &str, role: Option<Role>) {
        let version = self.versions.fetch_add(1, Ordering::SeqCst) + 1;
        self.invitations
            .remember_role(
                None,
                project,
                &AccountId::from(account),
                Version::of(version),
                role,
            )
            .await
            .expect("remembering a role should succeed");
    }

    pub async fn follow_ups(&self) -> Vec<Message> {
        self.outbox
            .deliver(100)
            .await
            .expect("delivering should succeed");

        self.published.heard()
    }

    pub async fn followed_up_by(&self, listeners: &[&dyn Listener]) {
        let mut handed = 0;
        loop {
            let follow_ups = self.follow_ups().await;
            if follow_ups.len() == handed {
                return;
            }
            for follow_up in &follow_ups[handed..] {
                for listener in listeners {
                    if listener.hears(&follow_up.routing) {
                        listener
                            .handle(follow_up)
                            .await
                            .expect("a follow-up is taken in");
                    }
                }
            }
            handed = follow_ups.len();
        }
    }

    /// The tokens of the invitations issued to an address, as `invitation.issued` tells them, oldest first.
    pub async fn tokens_issued_to(&self, address: &str) -> Vec<InvitationToken> {
        self.events
            .deliver(100)
            .await
            .expect("delivering should succeed");

        self.told
            .heard()
            .iter()
            .filter(|message| message.routing.to_string() == ISSUED)
            .filter_map(|message| {
                let told = eventpublishing::published_in::<InvitationEventDTO>(message)
                    .expect("an issued invitation is published");
                let InvitationEventDTO::Issued {
                    to,
                    token: Some(token),
                    ..
                } = told.event.body
                else {
                    return None;
                };

                (to == address).then(|| InvitationToken::presented(&token))
            })
            .collect()
    }

    /// The token of the invitation issued to an address last.
    pub async fn token_issued_to(&self, address: &str) -> InvitationToken {
        self.tokens_issued_to(address)
            .await
            .pop()
            .expect("an invitation should have been issued to the address")
    }
}
