use std::sync::Arc;

use access::{HearsAccess, KeptAccess, Role as MemberRole};
use acting::Acting;
use async_trait::async_trait;
use authorizing::{Act, Authorizer};
use clock::Clock;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, ServiceError, Version};
use throttling::Throttles;
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::catalog::{
    InvitationCatalog, InvitationSummary, InvitationToYou, ListedInvitation, Person, ProjectName,
    Status,
};
use crate::error::InvitationsError;
use crate::id::InvitationId;
use crate::invitation::{DeclineReason, InvitationError, InvitationEvent, KIND};
use crate::kept_blocks::{Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, KeptBlocks};
use crate::scope::{ProjectLink, Role, Scope};
use crate::service::InvitationService;
use crate::token::{InvitationToken, TokenKeys};

#[derive(Clone)]
pub struct InvitationsCore {
    service: InvitationService,
    transactions: Arc<dyn Transactions>,
    keys: Arc<dyn TokenKeys>,
    pub(crate) catalog: Arc<dyn InvitationCatalog>,
    kept_blocks: Arc<dyn KeptBlocks>,
    pub(crate) access: KeptAccess,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
    links_to: Option<String>,
}

impl InvitationsCore {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: Arc<dyn EventStore<InvitationEvent>>,
        transactions: Arc<dyn Transactions>,
        keys: Arc<dyn TokenKeys>,
        throttles: Arc<dyn Throttles>,
        catalog: Arc<dyn InvitationCatalog>,
        kept_blocks: Arc<dyn KeptBlocks>,
        access: KeptAccess,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            service: InvitationService::new(store, throttles, clock.clone()),
            transactions,
            keys,
            catalog,
            kept_blocks,
            access,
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

    /// Limits how many invitations one account may issue each hour.
    pub fn capping_invitations(self, each_hour: u32) -> Self {
        Self {
            service: self.service.capping(each_hour),
            ..self
        }
    }

    /// Returns where an invitation's link leads.
    /// Returns none if the instance does not know the URL it is served at.
    pub fn links_to(&self) -> Option<&str> {
        self.links_to.as_deref()
    }

    pub(crate) async fn issued(
        &self,
        to: &EmailAddress,
        scope: Scope,
        by_an_operator: bool,
        for_account: Option<AccountId>,
        agent: &Agent,
    ) -> Result<InvitationSummary, InvitationsError> {
        self.service.assert_admitted(to, agent).await?;
        let key = self.keys.key().await?;

        transacting::retrying!(&*self.transactions, |transaction| {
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

        Ok(self
            .catalog
            .people(std::slice::from_ref(account))
            .await?
            .into_iter()
            .next()
            .map(|you| you.email))
    }

    /// The invitations into projects still open to the account acting,
    /// but none into a project in the trash, or one the account blocks from inviting it.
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
        let mut waiting = Vec::new();
        for (summary, project, role) in open {
            if !self.catalog.is_in_the_trash(&project).await?
                && !self.blocks_inviting(&by.agent, &project).await?
            {
                waiting.push((summary, project, role));
            }
        }
        let open = waiting;
        let projects: Vec<ProjectLink> =
            open.iter().map(|(_, project, _)| project.clone()).collect();
        let names = self.catalog.project_names(&projects).await?;
        let issuers: Vec<AccountId> = open
            .iter()
            .filter_map(|(summary, _, _)| summary.issued_by.clone())
            .collect();
        let inviters = self.catalog.people(&issuers).await?;

        Ok(open
            .into_iter()
            .map(|(summary, project, role)| InvitationToYou {
                id: summary.id,
                project_name: names
                    .iter()
                    .find(|named| named.project == project)
                    .map(|named| named.name.clone()),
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
            .kept_blocks
            .is_blocked(&Block {
                by: BlockedBy::Account(account.clone()),
                subject: BlockedSubject::Project(project.clone()),
                from: BlockedFrom::Inviting,
            })
            .await?)
    }

    pub async fn withdraw(
        &self,
        by: &Acting,
        invitation: &InvitationId,
        expected: Option<Version>,
    ) -> Result<(), InvitationsError> {
        self.assert_may_withdraw(by, invitation).await?;

        transacting::retrying!(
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

        self.listed(self.catalog.listed_after(after, at_most).await?)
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

        self.listed(
            self.catalog
                .in_project_after(&project, after, at_most)
                .await?,
        )
        .await
    }

    /// The invitations as they stand now, each made for an account picked by its name named so.
    pub(crate) async fn listed(
        &self,
        summaries: Vec<InvitationSummary>,
    ) -> Result<Vec<ListedInvitation>, InvitationsError> {
        let now = self.clock.now();
        let picked: Vec<AccountId> = summaries
            .iter()
            .filter_map(|summary| summary.for_account.clone())
            .collect();
        let people = self.catalog.people(&picked).await?;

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
        match self.service.latest(invitation).await?.state.scope() {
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
        if self
            .authorizer
            .may(&by.agent, Act::Manage, project.as_str())
            .await?
        {
            Ok(())
        } else if self
            .authorizer
            .may(&by.agent, Act::Read, project.as_str())
            .await?
        {
            Err(InvitationsError::NotAnOwner)
        } else {
            Err(InvitationsError::ProjectNotThere)
        }
    }

    pub async fn accept(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
        by: &Agent,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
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
        transacting::joining!(&*self.transactions, within, |transaction| {
            settled(
                self.service
                    .decline(transaction, invitation, reason, &Agent::System)
                    .await,
            )?;

            Ok(())
        })
    }

    pub async fn decline_by_token(&self, token: &str) -> Result<(), InvitationsError> {
        let Some(summary) = self
            .catalog
            .with_digest(&InvitationToken::presented(token).digest())
            .await?
        else {
            return Err(InvitationsError::InvitationInvalid);
        };
        self.assert_not_expired(&summary)?;

        match transacting::retrying!(&*self.transactions, |transaction| {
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

    pub async fn remember_project_name(
        &self,
        within: Option<&mut Transaction>,
        named: &ProjectName,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_project_name(transaction, named)
                .await?;

            Ok(())
        })
    }

    /// Keeps a block as made, as of its version, unless it was forgotten.
    pub async fn remember_blocked(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        block: &Block,
        version: Version,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.kept_blocks
                .remember_blocked(transaction, id, block, version)
                .await?;

            Ok(())
        })
    }

    /// Keeps a block as lifted, as of its version, unless it was forgotten.
    pub async fn remember_lifted(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.kept_blocks
                .remember_lifted(transaction, id, version)
                .await?;

            Ok(())
        })
    }

    /// Lets go of a block forgotten, so that nothing heard of it later keeps it again.
    pub async fn forget_block(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.kept_blocks.forget(transaction, id, at).await?;

            Ok(())
        })
    }

    pub async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_trash(transaction, project, version, in_the_trash)
                .await?;

            Ok(())
        })
    }

    pub async fn lay_project_tombstone(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .lay_project_tombstone(transaction, project, at)
                .await?;

            Ok(())
        })
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, InvitationsError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            let projects = self
                .catalog
                .forget_project_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let invitations = self
                .catalog
                .forget_invitation_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let blocks = self
                .kept_blocks
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(projects + invitations + access + blocks)
        })
    }

    pub async fn remember_person(
        &self,
        within: Option<&mut Transaction>,
        person: &Person,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog.remember_person(transaction, person).await?;

            Ok(())
        })
    }

    /// Forgets a deleted account's name and address.
    pub async fn forget_person(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog.forget_person(transaction, account).await?;

            Ok(())
        })
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
    ) -> Result<Option<ProjectLink>, InvitationsError> {
        let standing = self.service.latest(invitation).await?;
        let summary = InvitationSummary::of(*invitation, standing.version, &standing.state);
        transacting::joining!(&*self.transactions, within, |transaction| {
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

    pub async fn withdraw_if_project_gone(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
        project: &ProjectLink,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            if self.catalog.has_project_tombstone(project).await? {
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
                settled(self.withdrawn_by_the_system(&summary.id).await)?;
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
            transacting::retrying!(&*self.transactions, |transaction| {
                self.service
                    .retire(transaction, invitation, &Agent::System)
                    .await
            })?;
        }

        Ok(due.len())
    }

    async fn withdrawn_by_the_system(
        &self,
        invitation: &InvitationId,
    ) -> Result<(), InvitationsError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            self.service
                .withdraw(transaction, invitation, None, &Agent::System)
                .await
        })
    }
}

#[async_trait]
impl HearsAccess for InvitationsCore {
    type Refused = InvitationsError;

    /// Stores an account's role in a project, or that the account is no longer a member.
    /// The members feature reports this at a version.
    /// The stored roles decide who may invite people into the project.
    async fn remember_role(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<MemberRole>,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_role(
                    transaction,
                    project,
                    account,
                    version,
                    role,
                    self.clock.now(),
                )
                .await?;

            Ok::<_, InvitationsError>(())
        })
    }

    /// Stores that a project's members were disbanded because the project was deleted.
    /// After this, nobody is a member of the project.
    async fn remember_disbanded(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_disbanded(transaction, project, version, self.clock.now())
                .await?;

            Ok::<_, InvitationsError>(())
        })
    }

    /// Stores whether a project is in the trash, as the projects feature reported it at a version.
    /// Nobody may invite people into a project in the trash.
    /// The list of invitations stores this separately.
    async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), InvitationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_trash(transaction, project, version, in_the_trash)
                .await?;

            Ok::<_, InvitationsError>(())
        })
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
