use std::sync::Arc;

use access::{HearsAccess, KeptAccess, Role};
use async_trait::async_trait;
use authorizing::{AccessWatch, Act, Authorizer};
use clock::Clock;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, ServiceError, Standing, Version};
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::catalog::{IdeaCatalog, IdeaSummary};
use crate::error::IdeasError;
use crate::id::IdeaId;
use crate::idea::{Idea, IdeaError, IdeaEvent, KIND, ProjectLink};
use crate::service::IdeaService;

#[derive(Clone)]
pub struct IdeasCore {
    clock: Arc<dyn Clock>,
    service: IdeaService,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn IdeaCatalog>,
    access: KeptAccess,
    authorizer: Arc<dyn Authorizer>,
}

impl IdeasCore {
    pub fn new(
        store: Arc<dyn EventStore<IdeaEvent>>,
        transactions: Arc<dyn Transactions>,
        catalog: Arc<dyn IdeaCatalog>,
        access: KeptAccess,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            service: IdeaService::new(store, clock.clone()),
            transactions,
            clock,
            catalog,
            access,
            authorizer,
        }
    }

    pub async fn list(&self, project: &str, agent: &Agent) -> Result<Vec<IdeaSummary>, IdeasError> {
        let project = ProjectLink::from(project);
        self.assert_may(agent, Act::Read, &project, || IdeasError::ProjectNotThere)
            .await?;

        Ok(self.catalog.in_project(&project).await?)
    }

    pub async fn capture(
        &self,
        project: &str,
        title: &str,
        agent: &Agent,
    ) -> Result<(IdeaId, Standing<Idea>), IdeasError> {
        let project = ProjectLink::from(project);
        self.assert_may(agent, Act::Write, &project, || IdeasError::ProjectNotThere)
            .await?;
        let id = transacting::retrying!(&*self.transactions, |transaction| {
            self.assert_project_still_there(transaction, &project)
                .await?;
            self.service
                .capture(transaction, &project, title, agent)
                .await
        })?;

        Ok((id, self.service.latest(&id).await?))
    }

    pub async fn read(&self, id: &str, agent: &Agent) -> Result<Standing<Idea>, IdeasError> {
        let id: IdeaId = id.parse()?;
        let standing = self.service.latest(&id).await?;
        self.assert_may(agent, Act::Read, standing.state.project(), || {
            not_found(&id)
        })
        .await?;

        Ok(standing)
    }

    pub async fn retitle(
        &self,
        id: &str,
        title: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Idea>, IdeasError> {
        let id = self.writable_idea(id, agent).await?;
        transacting::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .retitle(transaction, &id, title, expected, agent)
                    .await
            }
        )?;

        self.service.latest(&id).await
    }

    pub async fn discard(
        &self,
        id: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, IdeasError> {
        let id = self.writable_idea(id, agent).await?;

        transacting::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .discard(transaction, &id, expected, agent)
                    .await
            }
        )
    }

    pub async fn may_follow(&self, project: &str, agent: &Agent) -> Result<bool, IdeasError> {
        Ok(self.authorizer.may(agent, Act::Read, project).await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }

    pub async fn project_of(&self, id: &str) -> Result<ProjectLink, IdeasError> {
        let id: IdeaId = id.parse()?;

        Ok(self.service.latest(&id).await?.state.project().clone())
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, IdeasError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            let ideas = self
                .catalog
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok::<_, IdeasError>(ideas + access)
        })
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        id: &IdeaId,
    ) -> Result<(), IdeasError> {
        let standing = self.service.latest(id).await?;

        transacting::joining!(&*self.transactions, within, |transaction| {
            if standing.state.is_discarded() {
                self.catalog
                    .forget(transaction, id, self.clock.now())
                    .await?;
            } else if self
                .catalog
                .has_project_tombstone_within(transaction, standing.state.project())
                .await?
            {
                self.service
                    .discard(transaction, id, None, &Agent::System)
                    .await?;
            } else {
                self.catalog
                    .remember(
                        transaction,
                        &IdeaSummary::of(*id, standing.version, &standing.state),
                    )
                    .await?;
            }

            Ok(())
        })
    }

    pub async fn lay_project_tombstone(
        &self,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), IdeasError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            Ok(self
                .catalog
                .lay_project_tombstone(transaction, &ProjectLink::from(project), at)
                .await?)
        })
    }

    pub async fn sweep(
        &self,
        project: &str,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<IdeaId>, IdeasError> {
        let after = after.map(str::parse).transpose()?;
        let batch = self
            .catalog
            .in_project_after(&ProjectLink::from(project), after, at_most)
            .await?;

        for summary in &batch {
            match self
                .discard(&summary.id.to_string(), None, &Agent::System)
                .await
            {
                Ok(_) | Err(IdeasError::Events(ServiceError::Refused(IdeaError::Discarded))) => {}
                Err(refused) => return Err(refused),
            }
        }

        Ok(batch.iter().map(|summary| summary.id).collect())
    }

    /// Refuses a project that was deleted, as its tombstone tells.
    async fn assert_project_still_there(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), IdeasError> {
        if self
            .catalog
            .has_project_tombstone_within(transaction, project)
            .await?
        {
            return Err(IdeasError::ProjectNotThere);
        }

        Ok(())
    }

    /// Returns the id of an idea the agent may write, refusing one they may not.
    async fn writable_idea(&self, id: &str, agent: &Agent) -> Result<IdeaId, IdeasError> {
        let id: IdeaId = id.parse()?;
        let standing = self.service.latest(&id).await?;
        self.assert_may(agent, Act::Write, standing.state.project(), || {
            not_found(&id)
        })
        .await?;

        Ok(id)
    }

    /// Refuses unless the agent may act on the project.
    /// One who may read it but not act is told they are not an author, anyone else what `otherwise` gives.
    async fn assert_may(
        &self,
        agent: &Agent,
        act: Act,
        project: &ProjectLink,
        otherwise: impl FnOnce() -> IdeasError,
    ) -> Result<(), IdeasError> {
        if self.authorizer.may(agent, act, project.as_str()).await? {
            Ok(())
        } else if self
            .authorizer
            .may(agent, Act::Read, project.as_str())
            .await?
        {
            Err(IdeasError::NotAnAuthor)
        } else {
            Err(otherwise())
        }
    }
}

#[async_trait]
impl HearsAccess for IdeasCore {
    type Refused = IdeasError;

    /// Stores an account's role in a project, or that the account is no longer a member.
    /// The members feature reports this at a version.
    /// The stored roles decide who may see and change the project's ideas.
    async fn remember_role(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
    ) -> Result<(), IdeasError> {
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

            Ok::<_, IdeasError>(())
        })
    }

    /// Stores that a project's members were disbanded because the project was deleted.
    /// After this, nobody is a member of the project.
    async fn remember_disbanded(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
    ) -> Result<(), IdeasError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_disbanded(transaction, project, version, self.clock.now())
                .await?;

            Ok::<_, IdeasError>(())
        })
    }

    /// Stores whether a project is in the trash, as the projects feature reported it at a version.
    async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), IdeasError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_trash(transaction, project, version, in_the_trash)
                .await?;

            Ok::<_, IdeasError>(())
        })
    }
}

fn not_found(id: &IdeaId) -> IdeasError {
    IdeasError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(id),
        kind: KIND,
    })
}
