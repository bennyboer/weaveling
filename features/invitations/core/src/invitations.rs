use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use accounts_support::{AccountPeople, KnownAccounts, Person};
use acting::Acting;
use authorizing::{Act, Authorizer, Verdict};
use blocks_support::{Block, BlockedBy, BlockedFrom, BlockedSubject, KeepsBlocks, KnownBlocks};
use clock::Clock;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, ServiceError, Version};
use limits::{RateLimit, Throttles, TriesLimit};
use projects_support::{KeepsProjects, KnownProjects, ProjectNames};
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::catalog::{
    InvitationCatalog, InvitationSummary, InvitationToYou, ListedInvitation, Status,
};
use crate::error::InvitationsError;
use crate::id::InvitationId;
use crate::invitation::{DeclineReason, InvitationError, InvitationEvent, KIND};
use crate::scope::{ProjectLink, Role, Scope};
use crate::service::InvitationService;
use crate::token::{InvitationToken, TokenKeys};

/// What invitations keeps of its own: its events, its list, the key its links are made with,
/// the tombstones of what died, and the transactions they are written in.
pub struct InvitationStores {
    pub store: Arc<dyn EventStore<InvitationEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn InvitationCatalog>,
    pub keys: Arc<dyn TokenKeys>,
    pub tombstones: Arc<dyn Tombstones>,
}

/// What invitations keeps from other features' messages: the blocks, access, the accounts' people and the projects.
pub struct Remembered {
    pub blocks: Arc<dyn KnownBlocks>,
    pub access: AccessAuthorizer,
    pub accounts: AccountParts,
    pub projects: ProjectParts,
}

/// What invitations keeps of the accounts: how it is written, and the names and addresses it reads.
#[derive(Clone)]
pub struct AccountParts {
    pub kept: Arc<dyn KnownAccounts>,
    pub people: Arc<dyn AccountPeople>,
}

impl AccountParts {
    /// One store of what is kept of the accounts, handed over as each part invitations reads.
    pub fn of<T: KnownAccounts + AccountPeople + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            people: store,
        }
    }
}

/// What invitations keeps of the projects: how it is written, and the names it reads.
/// Whether a project is in the trash it reads from access, which keeps that already.
#[derive(Clone)]
pub struct ProjectParts {
    pub kept: Arc<dyn KnownProjects>,
    pub names: Arc<dyn ProjectNames>,
}

impl ProjectParts {
    /// One store of what is kept of the projects, handed over as each part invitations reads.
    pub fn of<T: KnownProjects + ProjectNames + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            names: store,
        }
    }
}

/// What decides who may do what, and how often: the authorizer and the throttles.
pub struct Guards {
    pub authorizer: Arc<dyn Authorizer>,
    pub throttles: Arc<dyn Throttles>,
}

#[derive(Clone)]
pub struct InvitationsCore {
    service: InvitationService,
    transactions: Arc<dyn Transactions>,
    keys: Arc<dyn TokenKeys>,
    pub(crate) catalog: Arc<dyn InvitationCatalog>,
    tombstones: Arc<dyn Tombstones>,
    blocks: Arc<dyn KnownBlocks>,
    pub(crate) access: AccessAuthorizer,
    pub(crate) accounts: AccountParts,
    pub(crate) projects: ProjectParts,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
    links_to: Option<String>,
}

impl InvitationsCore {
    pub fn new(
        stores: InvitationStores,
        remembered: Remembered,
        guards: Guards,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let InvitationStores {
            store,
            transactions,
            catalog,
            keys,
            tombstones,
        } = stores;
        let Remembered {
            blocks,
            access,
            accounts,
            projects,
        } = remembered;
        let Guards {
            authorizer,
            throttles,
        } = guards;

        Self {
            service: InvitationService::new(store, throttles, clock.clone()),
            transactions,
            keys,
            catalog,
            tombstones,
            blocks,
            access,
            accounts,
            projects,
            authorizer,
            clock,
            links_to: None,
        }
    }

    /// Sets the URL the instance is served at, as configured.
    /// The link notifications mails leads there; without it, inviting is refused.
    pub fn linking_to(self, public_url: &str) -> Self {
        Self {
            links_to: Some(public_url.trim().trim_end_matches('/').to_owned()),
            ..self
        }
    }

    /// Limits how many invitations one account may issue in each stretch of time.
    pub fn limiting_invitations(self, allowed: RateLimit) -> Self {
        Self {
            service: self.service.limiting(allowed),
            ..self
        }
    }

    /// Lets one address be invited so many times free, before each further time waits.
    pub fn limiting_inviting_an_address(self, limit: TriesLimit) -> Self {
        Self {
            service: self.service.limiting_inviting_an_address(limit),
            ..self
        }
    }

    /// Returns where an invitation's link leads.
    /// Returns none if the instance does not know the URL it is served at.
    pub fn links_to(&self) -> Option<&str> {
        self.links_to.as_deref()
    }

    pub(crate) async fn issue(
        &self,
        to: &EmailAddress,
        scope: Scope,
        by_an_operator: bool,
        for_account: Option<AccountId>,
        agent: &Agent,
    ) -> Result<InvitationSummary, InvitationsError> {
        self.service.assert_admitted(to, agent).await?;
        let key = self.keys.key().await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            let summary = self
                .service
                .issue(
                    transaction,
                    &key,
                    to,
                    scope.clone(),
                    by_an_operator,
                    for_account.clone(),
                    agent,
                )
                .await?;

            Ok(summary)
        })
    }

    pub async fn address_of(
        &self,
        agent: &Agent,
    ) -> Result<Option<EmailAddress>, InvitationsError> {
        let Agent::Account(account) = agent else {
            return Ok(None);
        };

        Ok(self.accounts.people.address_of(None, account).await?)
    }

    /// The invitations into projects still open to the account acting,
    /// but none into a project deleted or in the trash, or one the account blocks from inviting it.
    pub async fn invitations_to(
        &self,
        by: &Acting,
    ) -> Result<Vec<InvitationToYou>, InvitationsError> {
        let Some(address) = self.address_of(&by.agent).await? else {
            return Ok(Vec::new());
        };
        let now = self.clock.now();
        let open: Vec<(InvitationSummary, ProjectLink, Role)> = self
            .catalog
            .open_to(&address)
            .await?
            .into_iter()
            .filter(|summary| summary.status(now) == Some(Status::Open))
            .filter_map(|summary| match summary.scope.clone() {
                Scope::Project { project, role } => Some((summary, project, role)),
                Scope::Instance => None,
            })
            .collect();
        let into: Vec<&str> = open
            .iter()
            .map(|(_, project, _)| project.as_str())
            .collect();
        let deleted = self.projects.kept.deleted_among(None, &into).await?;
        let mut waiting = Vec::new();
        for (summary, project, role) in open {
            if !deleted.contains(project.as_str())
                && !self.access.lies_in_the_trash(project.as_str()).await?
                && !self.blocks_inviting(&by.agent, &project).await?
            {
                waiting.push((summary, project, role));
            }
        }
        let open = waiting;
        let projects: Vec<ProjectLink> =
            open.iter().map(|(_, project, _)| project.clone()).collect();
        let asked: Vec<&str> = projects.iter().map(ProjectLink::as_str).collect();
        let names = self.projects.names.names_of(None, &asked).await?;
        let issuers: Vec<AccountId> = open
            .iter()
            .filter_map(|(summary, _, _)| summary.issued_by.clone())
            .collect();
        let inviters = self.accounts.people.people(None, &issuers).await?;

        Ok(open
            .into_iter()
            .map(|(summary, project, role)| InvitationToYou {
                id: summary.id,
                project_name: names.get(project.as_str()).cloned(),
                invited_by: inviters
                    .iter()
                    .find(|person| Some(&person.account) == summary.issued_by.as_ref())
                    .map(|person| person.name.clone()),
                project,
                role,
                until: summary.until,
            })
            .collect())
    }

    /// Whether the account acting blocks the project from inviting it.
    async fn blocks_inviting(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<bool, InvitationsError> {
        let Agent::Account(account) = agent else {
            return Ok(false);
        };

        Ok(self
            .blocks
            .is_blocked(
                None,
                &Block {
                    by: BlockedBy::Account(account.clone()),
                    subject: BlockedSubject::Project(project.to_string()),
                    from: BlockedFrom::Inviting,
                },
            )
            .await?)
    }

    pub async fn withdraw(
        &self,
        by: &Acting,
        invitation: &InvitationId,
        expected: Option<Version>,
    ) -> Result<(), InvitationsError> {
        self.assert_may_withdraw(by, invitation).await?;

        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .withdraw(transaction, invitation, expected, &by.agent)
                    .await
            }
        )
    }

    pub async fn instance_invitations(
        &self,
        by: &Acting,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<ListedInvitation>, InvitationsError> {
        assert_operator(by)?;

        self.to_listed_invitations(self.catalog.listed_after(after, at_most).await?)
            .await
    }

    pub async fn project_invitations(
        &self,
        by: &Acting,
        project: &str,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<ListedInvitation>, InvitationsError> {
        let project = ProjectLink::from(project);
        self.assert_owner_of(by, &project).await?;

        self.to_listed_invitations(
            self.catalog
                .in_project_after(&project, after, at_most)
                .await?,
        )
        .await
    }

    /// The invitations as they stand now, each made for an account picked by its name named so.
    pub(crate) async fn to_listed_invitations(
        &self,
        summaries: Vec<InvitationSummary>,
    ) -> Result<Vec<ListedInvitation>, InvitationsError> {
        let now = self.clock.now();
        let picked: Vec<AccountId> = summaries
            .iter()
            .filter_map(|summary| summary.for_account.clone())
            .collect();
        let people = self.accounts.people.people(None, &picked).await?;

        Ok(summaries
            .into_iter()
            .filter_map(|summary| {
                let name = summary.for_account.as_ref().and_then(|account| {
                    people
                        .iter()
                        .find(|person| &person.account == account)
                        .map(|person| person.name.clone())
                });
                summary.status(now).map(|status| ListedInvitation {
                    summary,
                    status,
                    name,
                })
            })
            .collect())
    }

    /// Refuses unless the agent may withdraw the invitation: an operator one into the instance,
    /// and an owner of its project one into a project, which is not there to anyone else.
    async fn assert_may_withdraw(
        &self,
        by: &Acting,
        invitation: &InvitationId,
    ) -> Result<(), InvitationsError> {
        match self.service.latest(None, invitation).await?.state.scope() {
            Scope::Instance => assert_operator(by),
            Scope::Project { project, .. } => {
                self.assert_owner_of(by, project)
                    .await
                    .map_err(|refused| match refused {
                        InvitationsError::ProjectNotThere => not_found(invitation),
                        refused => refused,
                    })
            }
        }
    }

    /// Refuses unless the agent owns the project: a member who may only read it is no owner,
    /// and to anyone else it is not there.
    pub(crate) async fn assert_owner_of(
        &self,
        by: &Acting,
        project: &ProjectLink,
    ) -> Result<(), InvitationsError> {
        match self
            .authorizer
            .verdict(None, &by.agent, Act::Manage, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(InvitationsError::NotAnOwner),
            Verdict::NotThere => Err(InvitationsError::ProjectNotThere),
        }
    }

    pub async fn accept(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
        by: &Agent,
    ) -> Result<(), InvitationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            settled(self.service.accept(transaction, invitation, by).await)?;

            Ok(())
        })
    }

    pub async fn decline(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
        reason: DeclineReason,
    ) -> Result<(), InvitationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            settled(
                self.service
                    .decline(transaction, invitation, reason, &Agent::System)
                    .await,
            )?;

            Ok(())
        })
    }

    pub async fn decline_by_token(&self, token: &str) -> Result<(), InvitationsError> {
        let summary = self
            .catalog
            .with_digest(&InvitationToken::presented(token).digest())
            .await?
            .ok_or(InvitationsError::InvitationInvalid)?;
        self.assert_not_expired(&summary)?;

        match transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .decline(
                    transaction,
                    &summary.id,
                    DeclineReason::TurnedDown,
                    &Agent::System,
                )
                .await
        }) {
            Err(InvitationsError::Events(ServiceError::Refused(
                InvitationError::AlreadyAccepted | InvitationError::Withdrawn,
            ))) => Err(InvitationsError::InvitationInvalid),
            declined => declined,
        }
    }

    /// Refuses an invitation that expired.
    fn assert_not_expired(&self, summary: &InvitationSummary) -> Result<(), InvitationsError> {
        if summary.status(self.clock.now()) == Some(Status::Expired) {
            return Err(InvitationsError::InvitationExpired);
        }

        Ok(())
    }

    /// Forgets whole the invitations retired before the time given, at most `at_most` of them,
    /// their events and the mark of when they ended. Tells how many it looked at.
    pub async fn forget_ended_invitations(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, InvitationsError> {
        self.service
            .forget_ended_before(&*self.transactions, before, at_most)
            .await
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, InvitationsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let laid = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(laid + access)
        })
    }

    pub async fn remember_person(
        &self,
        within: Option<&mut Transaction>,
        person: &Person,
    ) -> Result<(), InvitationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.accounts
                .kept
                .remember_name(transaction, &person.account, &person.name)
                .await?;
            self.accounts
                .kept
                .remember_address(transaction, &person.account, &person.email)
                .await?;

            Ok(())
        })
    }

    /// Forgets a deleted account's name and address.
    pub async fn forget_person(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<(), InvitationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.accounts
                .kept
                .forget(transaction, account, self.clock.now())
                .await?;

            Ok(())
        })
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
    ) -> Result<Option<ProjectLink>, InvitationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self
                .service
                .latest(Some(&mut *transaction), invitation)
                .await?;
            let summary = InvitationSummary::of(*invitation, standing.version, &standing.state);
            if standing.state.is_retired() {
                self.catalog
                    .forget(transaction, invitation, self.clock.now())
                    .await?;
                return Ok(None);
            }
            self.catalog.remember(transaction, &summary).await?;

            Ok(summary.scope.project().cloned())
        })
    }

    /// The ids of every invitation recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn invitation_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<InvitationId>, InvitationsError> {
        let after: Option<InvitationId> = after.map(str::parse).transpose()?;

        self.service.ids_after(after.as_ref(), at_most).await
    }

    /// The ids of every invitation catalogued, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<InvitationId>, InvitationsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.catalog.ids_after(after, at_most).await?)
    }

    /// How many invitations are catalogued, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, InvitationsError> {
        Ok(self.catalog.count().await?)
    }

    /// Catalogues an invitation again from its stream, for a rebuild.
    /// An invitation whose stream is gone is forgotten.
    /// One into a project gone is withdrawn, as the listener asks for after cataloguing.
    pub async fn recatalogue(&self, invitation: &str) -> Result<(), InvitationsError> {
        let id: InvitationId = invitation.parse()?;
        let recorded = self.service.latest_if_any(None, &id).await?.is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if !recorded {
                self.catalog
                    .forget(transaction, &id, self.clock.now())
                    .await?;
            } else if let Some(project) = self.catalogue(Some(&mut *transaction), &id).await? {
                self.withdraw_if_project_gone(Some(transaction), &id, &project)
                    .await?;
            }

            Ok::<_, InvitationsError>(())
        })
    }

    pub async fn withdraw_if_project_gone(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
        project: &ProjectLink,
    ) -> Result<(), InvitationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            if self
                .projects
                .kept
                .is_deleted(Some(&mut *transaction), project.as_str())
                .await?
            {
                settled(
                    self.service
                        .withdraw(transaction, invitation, None, &Agent::System)
                        .await,
                )?;
            }

            Ok(())
        })
    }

    pub async fn sweep(&self, project: &str) -> Result<(), InvitationsError> {
        let project = ProjectLink::from(project);
        let mut after = None;

        loop {
            let page = self
                .catalog
                .in_project_after(&project, after.as_ref(), SWEPT_EACH_PAGE)
                .await?;
            for summary in &page {
                settled(self.withdraw_as_the_system(&summary.id).await)?;
            }
            let Some(last) = page.last().filter(|_| page.len() == SWEPT_EACH_PAGE) else {
                return Ok(());
            };
            after = Some(last.id);
        }
    }

    pub async fn retire_due(&self, at_most: usize) -> Result<usize, InvitationsError> {
        let due = self
            .catalog
            .due_for_retiring(self.clock.now(), at_most)
            .await?;
        for invitation in &due {
            transactions::retrying!(&*self.transactions, |transaction| {
                self.service
                    .retire(transaction, invitation, &Agent::System)
                    .await
            })?;
        }

        Ok(due.len())
    }

    async fn withdraw_as_the_system(
        &self,
        invitation: &InvitationId,
    ) -> Result<(), InvitationsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .withdraw(transaction, invitation, None, &Agent::System)
                .await
        })
    }
}

/// The stored roles decide who may invite people into the project.
/// Nobody may invite people into a project in the trash.
/// The list of invitations stores this separately.
#[async_trait::async_trait]
impl KeepsAccess for InvitationsCore {
    type Refused = InvitationsError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }

    /// Tells those invited into the project, as their invitations into it show whether it is in the trash.
    async fn trash_changed(
        &self,
        transaction: &mut Transaction,
        project: &str,
        _version: Version,
    ) -> Result<(), InvitationsError> {
        Ok(self
            .catalog
            .project_changed(transaction, &ProjectLink::from(project))
            .await?)
    }
}

const SWEPT_EACH_PAGE: usize = 100;

fn not_found(invitation: &InvitationId) -> InvitationsError {
    InvitationsError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(invitation),
        kind: KIND,
    })
}

/// Refuses anyone who does not act as an operator.
pub(crate) fn assert_operator(by: &Acting) -> Result<(), InvitationsError> {
    if by.operator {
        Ok(())
    } else {
        Err(InvitationsError::NotAnOperator)
    }
}

fn settled(outcome: Result<(), InvitationsError>) -> Result<(), InvitationsError> {
    match outcome {
        Err(InvitationsError::Events(ServiceError::Refused(
            InvitationError::AlreadyAccepted
            | InvitationError::Withdrawn
            | InvitationError::Declined,
        ))) => Ok(()),
        outcome => outcome,
    }
}

impl KeepsProjects for InvitationsCore {
    type Refused = InvitationsError;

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

impl KeepsBlocks for InvitationsCore {
    type Refused = InvitationsError;

    fn blocks(&self) -> &dyn KnownBlocks {
        &*self.blocks
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}
