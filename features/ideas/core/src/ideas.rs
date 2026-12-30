use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{AccessWatch, Act, Authorizer, Verdict};
use clock::Clock;
use eventsourcing::{Agent, AggregateId, EventStore, ServiceError, Standing, Version};
use limits::Limit;
use projects_support::{KeepsProjects, KnownProjects};
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};
use trash_keeping::{KEPT_IN_THE_TRASH_FOR, Trash};

use crate::catalog::{IdeaCatalog, IdeaSummary, InTheTrash};
use crate::error::IdeasError;
use crate::id::IdeaId;
use crate::idea::{Idea, IdeaError, IdeaEvent, KIND, ProjectLink};
use crate::service::IdeaService;

/// The ideas of one project.
pub const IDEAS_PER_PROJECT: Limit = Limit::of("ideas in one project", 10_000);

/// What ideas keeps of its own: its events, its list, the tombstones of what died,
/// the trash deleted ideas wait in, and the transactions they are written in.
pub struct IdeaStores {
    pub store: Arc<dyn EventStore<IdeaEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn IdeaCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub trash: Arc<dyn Trash>,
}

/// What ideas keeps from other features' messages: which projects were deleted, and access.
pub struct Remembered {
    pub projects: Arc<dyn KnownProjects>,
    pub access: AccessAuthorizer,
}

#[derive(Clone)]
pub struct IdeasCore {
    clock: Arc<dyn Clock>,
    service: IdeaService,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn IdeaCatalog>,
    tombstones: Arc<dyn Tombstones>,
    trash: Arc<dyn Trash>,
    projects: Arc<dyn KnownProjects>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
}

impl IdeasCore {
    pub fn new(
        stores: IdeaStores,
        remembered: Remembered,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let IdeaStores {
            store,
            transactions,
            catalog,
            tombstones,
            trash,
        } = stores;
        let Remembered { projects, access } = remembered;

        Self {
            service: IdeaService::new(store, clock.clone()),
            transactions,
            clock,
            catalog,
            tombstones,
            trash,
            projects,
            access,
            authorizer,
        }
    }

    /// Lists at most so many of the project's ideas, those after the one named, in the order of their ids.
    /// Ideas in the trash are left out.
    pub async fn list(
        &self,
        project: &str,
        after: Option<&str>,
        at_most: usize,
        agent: &Agent,
    ) -> Result<Vec<IdeaSummary>, IdeasError> {
        let project = ProjectLink::from(project);
        self.assert_may(agent, Act::Read, &project, || IdeasError::ProjectNotThere)
            .await?;
        let after = after.map(str::parse).transpose()?;

        Ok(self
            .catalog
            .in_project_after(&project, after, at_most, InTheTrash::LeftOut)
            .await?)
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
        self.assert_room_for_another(&project).await?;
        let id = transactions::retrying!(&*self.transactions, |transaction| {
            self.assert_project_still_there(transaction, &project)
                .await?;
            self.service
                .capture(transaction, &project, title, agent)
                .await
        })?;

        Ok((id, self.service.latest(None, &id).await?))
    }

    /// Refuses an idea more than a project may hold.
    /// The list counted is kept a moment after each change, so it may lag an idea or two behind.
    async fn assert_room_for_another(&self, project: &ProjectLink) -> Result<(), IdeasError> {
        let held = self
            .catalog
            .count_in_project(project, InTheTrash::Included)
            .await?;

        Ok(IDEAS_PER_PROJECT.assert_room_for(1, held)?)
    }

    pub async fn read(&self, id: &str, agent: &Agent) -> Result<Standing<Idea>, IdeasError> {
        let id: IdeaId = id.parse()?;
        let standing = self.service.latest(None, &id).await?;
        self.assert_may(agent, Act::Read, standing.state.project(), || {
            not_found(&id)
        })
        .await?;
        if standing.state.is_deleted() {
            return Err(IdeasError::Events(ServiceError::Refused(
                IdeaError::Deleted,
            )));
        }
        if standing.state.is_trashed() {
            return Err(IdeasError::Events(ServiceError::Refused(
                IdeaError::Trashed,
            )));
        }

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
        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .retitle(transaction, &id, title, expected, agent)
                    .await
            }
        )?;

        self.service.latest(None, &id).await
    }

    pub async fn delete(
        &self,
        id: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, IdeasError> {
        let id = self.writable_idea(id, agent).await?;

        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                let deleted = self
                    .service
                    .delete(transaction, &id, expected, agent)
                    .await?;
                self.trash
                    .take_out(transaction, KIND.as_str(), &id.to_string())
                    .await?;

                Ok::<_, IdeasError>(deleted)
            }
        )
    }

    /// Puts an idea into the project's trash, from where it can be restored for a while.
    /// An idea already in the trash stays there until the time it was given first, whatever version is asked for.
    pub async fn trash(
        &self,
        id: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<(), IdeasError> {
        let id = self.writable_idea(id, agent).await?;
        let until = self.clock.now() + KEPT_IN_THE_TRASH_FOR;

        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                let current = self.service.latest(Some(&mut *transaction), &id).await?;
                if current.state.is_trashed() {
                    return Ok(());
                }
                self.service
                    .trash(transaction, &id, until, expected, agent)
                    .await?;

                Ok::<_, IdeasError>(
                    self.trash
                        .put_into(transaction, KIND.as_str(), &id.to_string(), until)
                        .await?,
                )
            }
        )
    }

    /// Takes an idea out of the trash, back into its project.
    pub async fn restore(&self, id: &str, agent: &Agent) -> Result<(), IdeasError> {
        let id = self.writable_idea(id, agent).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.service.restore(transaction, &id, agent).await?;
            self.trash
                .take_out(transaction, KIND.as_str(), &id.to_string())
                .await?;

            Ok::<_, IdeasError>(())
        })
    }

    /// Deletes an idea in the trash for good, before its time there is over.
    pub async fn purge_now(&self, id: &str, agent: &Agent) -> Result<(), IdeasError> {
        let id = self.writable_idea(id, agent).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.service.purge(transaction, &id, agent).await?;
            self.trash
                .take_out(transaction, KIND.as_str(), &id.to_string())
                .await?;

            Ok::<_, IdeasError>(())
        })
    }

    /// Deletes an idea for good once its time in the trash is over, and takes it out of the trash.
    /// An idea already deleted with its project, or restored meanwhile, counts as done.
    /// An idea put into the trash again since it fell due is left there, until its new time is over.
    pub async fn purge(&self, id: &str) -> Result<(), IdeasError> {
        let id: IdeaId = id.parse()?;
        let now = self.clock.now();

        transactions::retrying!(&*self.transactions, |transaction| {
            if let Some(idea) = self
                .service
                .latest_if_any(Some(&mut *transaction), &id)
                .await?
                && idea.state.trashed_until().is_some_and(|until| until > now)
            {
                return Ok(());
            }
            match self.service.purge(transaction, &id, &Agent::System).await {
                Ok(_)
                | Err(IdeasError::Events(ServiceError::Refused(
                    IdeaError::Deleted | IdeaError::NotTrashed,
                ))) => {}
                Err(failure) => return Err(failure),
            }
            self.trash
                .take_out(transaction, KIND.as_str(), &id.to_string())
                .await?;

            Ok(())
        })
    }

    pub async fn may_follow(&self, project: &str, agent: &Agent) -> Result<bool, IdeasError> {
        Ok(self.authorizer.may(None, agent, Act::Read, project).await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }

    pub async fn project_of(&self, id: &str) -> Result<ProjectLink, IdeasError> {
        let id: IdeaId = id.parse()?;

        Ok(self
            .service
            .latest(None, &id)
            .await?
            .state
            .project()
            .clone())
    }

    /// Forgets whole the ideas deleted before the time given, at most `at_most` of them,
    /// their events and the mark of when they ended. Tells how many it looked at.
    pub async fn forget_ended_ideas(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, IdeasError> {
        self.service
            .forget_ended_before(&*self.transactions, before, at_most)
            .await
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, IdeasError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let laid = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok::<_, IdeasError>(laid + access)
        })
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        id: &IdeaId,
    ) -> Result<(), IdeasError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self.service.latest(Some(&mut *transaction), id).await?;
            if standing.state.is_deleted() {
                self.catalog
                    .forget(transaction, id, self.clock.now())
                    .await?;
            } else if self
                .projects
                .is_deleted(Some(&mut *transaction), standing.state.project().as_str())
                .await?
            {
                self.service
                    .delete(transaction, id, None, &Agent::System)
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

    /// The ids of every idea recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn idea_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<IdeaId>, IdeasError> {
        let after: Option<IdeaId> = after.map(str::parse).transpose()?;

        self.service.ids_after(after.as_ref(), at_most).await
    }

    /// The ids of every idea catalogued, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<IdeaId>, IdeasError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.catalog.ids_after(after, at_most).await?)
    }

    /// How many ideas are catalogued, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, IdeasError> {
        Ok(self.catalog.count().await?)
    }

    /// Catalogues an idea again from its stream, for a rebuild.
    /// An idea whose stream is gone is forgotten.
    pub async fn recatalogue(&self, idea: &str) -> Result<(), IdeasError> {
        let id: IdeaId = idea.parse()?;
        let recorded = self.service.latest_if_any(None, &id).await?.is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(transaction), &id).await?;
            } else {
                self.catalog
                    .forget(transaction, &id, self.clock.now())
                    .await?;
            }

            Ok::<_, IdeasError>(())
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
            .in_project_after(
                &ProjectLink::from(project),
                after,
                at_most,
                InTheTrash::Included,
            )
            .await?;

        for summary in &batch {
            match self
                .delete(&summary.id.to_string(), None, &Agent::System)
                .await
            {
                Ok(_) | Err(IdeasError::Events(ServiceError::Refused(IdeaError::Deleted))) => {}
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
            .projects
            .is_deleted(Some(transaction), project.as_str())
            .await?
        {
            return Err(IdeasError::ProjectNotThere);
        }

        Ok(())
    }

    /// Returns the id of an idea the agent may write, refusing one they may not.
    async fn writable_idea(&self, id: &str, agent: &Agent) -> Result<IdeaId, IdeasError> {
        let id: IdeaId = id.parse()?;
        let standing = self.service.latest(None, &id).await?;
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
        match self
            .authorizer
            .verdict(None, agent, act, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(IdeasError::NotAnAuthor),
            Verdict::NotThere => Err(otherwise()),
        }
    }
}

/// The stored roles decide who may see and change the project's ideas.
impl KeepsAccess for IdeasCore {
    type Refused = IdeasError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

impl KeepsProjects for IdeasCore {
    type Refused = IdeasError;

    fn kept_projects(&self) -> &dyn KnownProjects {
        &*self.projects
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

fn not_found(id: &IdeaId) -> IdeasError {
    IdeasError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(id),
        kind: KIND,
    })
}
