use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{AccessWatch, Act, Authorizer, Readable, Verdict};
use clock::Clock;
use eventsourcing::{Agent, EventStore, ServiceError, Standing, Version};
use limits::{Admission, Limit, RateLimit, RateLimiter, Throttles};
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};
use trash_keeping::{KEPT_IN_THE_TRASH_FOR, Trash};

use crate::catalog::{ProjectCatalog, ProjectSummary};
use crate::error::ProjectsError;
use crate::id::ProjectId;
use crate::project::{KIND, Project, ProjectError, ProjectEvent};
use crate::service::{self, ProjectService, RawDetails};

/// How many projects one account may start in each stretch of time, unless the operator
/// says otherwise, so that an account taken over cannot fill the instance with projects.
pub const STARTING_PROJECTS_ALLOWED: RateLimit = RateLimit::hourly(5);

/// The projects one account may hold: those it is a member of, and those in the trash it owns.
/// The operator may set it otherwise, as `[limits] projects_each_account`.
pub const PROJECTS_PER_ACCOUNT: Limit = Limit::of("projects of one account", 200);

/// What the projects started are counted under, for each account and stretch of time.
const STARTING_PROJECTS: &str = "starting-projects";

/// What projects keeps of its own: its events, its list, the trash deleted projects wait in,
/// the tombstones of deleted projects, and the transactions they are written in.
pub struct ProjectStores {
    pub store: Arc<dyn EventStore<ProjectEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn ProjectCatalog>,
    pub trash: Arc<dyn Trash>,
    pub tombstones: Arc<dyn Tombstones>,
    /// Counts the projects each account starts, so it waits once it started too many.
    pub throttles: Arc<dyn Throttles>,
}

#[derive(Clone)]
pub struct ProjectsCore {
    clock: Arc<dyn Clock>,
    service: ProjectService,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn ProjectCatalog>,
    trash: Arc<dyn Trash>,
    tombstones: Arc<dyn Tombstones>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
    starting: RateLimiter,
    each_account: Limit,
}

impl ProjectsCore {
    pub fn new(
        stores: ProjectStores,
        access: AccessAuthorizer,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let ProjectStores {
            store,
            transactions,
            catalog,
            trash,
            tombstones,
            throttles,
        } = stores;

        Self {
            service: ProjectService::new(store, clock.clone()),
            transactions,
            clock,
            catalog,
            trash,
            tombstones,
            access,
            authorizer,
            starting: RateLimiter::new(STARTING_PROJECTS, STARTING_PROJECTS_ALLOWED, throttles),
            each_account: PROJECTS_PER_ACCOUNT,
        }
    }

    /// Limits how many projects one account may hold.
    pub fn keeping_projects_each_account(self, most: usize) -> Self {
        Self {
            each_account: self.each_account.at_most(most),
            ..self
        }
    }

    /// Limits how many projects one account may start in each stretch of time.
    pub fn limiting_starting(self, allowed: RateLimit) -> Self {
        Self {
            starting: self.starting.allowing(allowed),
            ..self
        }
    }

    pub async fn list(&self, agent: &Agent) -> Result<Vec<ProjectSummary>, ProjectsError> {
        match self.authorizer.readable_by(agent).await? {
            Readable::Everything => Ok(self.catalog.all().await?),
            Readable::Only(projects) => {
                let ids: Vec<ProjectId> = projects
                    .iter()
                    .filter_map(|project| project.parse().ok())
                    .collect();

                Ok(self.catalog.among(&ids).await?)
            }
        }
    }

    pub async fn start(
        &self,
        name: &str,
        details: &RawDetails<'_>,
        agent: &Agent,
    ) -> Result<(ProjectId, Standing<Project>), ProjectsError> {
        self.assert_room_for_another(agent).await?;
        self.assert_may_start_another(agent).await?;
        let id = transactions::retrying!(&*self.transactions, |transaction| {
            self.service.start(transaction, name, details, agent).await
        })?;
        self.count_started(agent).await?;

        Ok((id, self.service.latest(&id).await?))
    }

    /// Refuses an account a project more than it may have: those it is a member of, and those in the trash it owns.
    /// What the count reads is heard a moment after each change, so it may lag a project or two behind.
    async fn assert_room_for_another(&self, agent: &Agent) -> Result<(), ProjectsError> {
        let Agent::Account(account) = agent else {
            return Ok(());
        };
        let held = self.access.projects_of(account).await?.len()
            + self.access.trash_owned_by(account).await?.len();

        Ok(self.each_account.assert_room_for(1, held)?)
    }

    /// Holds an account back once it started its projects of the hour.
    /// Nobody else starts projects often enough to be counted.
    async fn assert_may_start_another(&self, agent: &Agent) -> Result<(), ProjectsError> {
        let Agent::Account(account) = agent else {
            return Ok(());
        };
        match self
            .starting
            .admission_about(account.as_str(), self.clock.now())
            .await?
        {
            Admission::Admitted => Ok(()),
            Admission::Wait(wait) => Err(ProjectsError::TooOften { wait }),
        }
    }

    /// Counts one project an account started, once it is started, so a start refused uses up nothing.
    async fn count_started(&self, agent: &Agent) -> Result<(), ProjectsError> {
        let Agent::Account(account) = agent else {
            return Ok(());
        };

        Ok(self
            .starting
            .count_about(account.as_str(), self.clock.now())
            .await?)
    }

    pub async fn read(&self, id: &str, agent: &Agent) -> Result<Standing<Project>, ProjectsError> {
        let id: ProjectId = id.parse()?;
        self.assert_may(agent, Act::Read, &id).await?;

        self.service.latest(&id).await
    }

    pub async fn rename(
        &self,
        id: &str,
        name: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Project>, ProjectsError> {
        let id: ProjectId = id.parse()?;
        self.assert_may(agent, Act::Manage, &id).await?;
        self.assert_not_in_the_trash(&id).await?;
        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .rename(transaction, &id, name, expected, agent)
                    .await
            }
        )?;

        self.service.latest(&id).await
    }

    pub async fn change_details(
        &self,
        id: &str,
        details: &RawDetails<'_>,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Project>, ProjectsError> {
        let id: ProjectId = id.parse()?;
        self.assert_may(agent, Act::Manage, &id).await?;
        self.assert_not_in_the_trash(&id).await?;
        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .change_details(transaction, &id, details, expected, agent)
                    .await
            }
        )?;

        self.service.latest(&id).await
    }

    pub async fn trash(
        &self,
        id: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<(), ProjectsError> {
        let id: ProjectId = id.parse()?;
        self.assert_may(agent, Act::Manage, &id).await?;
        let until = self.clock.now() + KEPT_IN_THE_TRASH_FOR;

        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                match self
                    .service
                    .trash(transaction, &id, until, expected, agent)
                    .await
                {
                    Err(ProjectsError::Events(ServiceError::Refused(
                        ProjectError::AlreadyTrashed,
                    ))) => Ok(()),
                    Err(failure) => Err(failure),
                    Ok(_) => Ok(self
                        .trash
                        .put_into(transaction, KIND.as_str(), &id.to_string(), until)
                        .await?),
                }
            }
        )
    }

    pub async fn restore(&self, id: &str, agent: &Agent) -> Result<(), ProjectsError> {
        let id: ProjectId = id.parse()?;
        self.assert_may(agent, Act::Restore, &id).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.service.restore(transaction, &id, agent).await?;
            self.trash
                .take_out(transaction, KIND.as_str(), &id.to_string())
                .await?;

            Ok(())
        })
    }

    pub async fn trash_list(&self, agent: &Agent) -> Result<Vec<ProjectSummary>, ProjectsError> {
        let mut theirs = Vec::new();
        for trashed in self.catalog.in_the_trash().await? {
            if self
                .authorizer
                .may(None, agent, Act::Restore, &trashed.id.to_string())
                .await?
            {
                theirs.push(trashed);
            }
        }

        Ok(theirs)
    }

    pub async fn purge(&self, project: &str) -> Result<(), ProjectsError> {
        let id: ProjectId = project.parse()?;

        transactions::retrying!(&*self.transactions, |transaction| {
            match self
                .service
                .delete(transaction, &id, None, &Agent::System)
                .await
            {
                Ok(_)
                | Err(ProjectsError::Events(ServiceError::Refused(
                    ProjectError::NotTrashed | ProjectError::Deleted,
                ))) => {}
                Err(failure) => return Err(failure),
            }
            self.trash
                .take_out(transaction, KIND.as_str(), &id.to_string())
                .await?;

            Ok(())
        })
    }

    /// Deletes a project that nobody is left in, as reported by its members.
    /// This works whether the project is in the trash or not.
    /// It also takes the project out of the trash.
    pub async fn delete_abandoned(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<(), ProjectsError> {
        let id: ProjectId = project.parse()?;

        transactions::joining!(&*self.transactions, within, |transaction| {
            match self.service.delete_abandoned(transaction, &id).await {
                Ok(_)
                | Err(ProjectsError::Events(ServiceError::Refused(ProjectError::Deleted))) => {}
                Err(failure) => return Err(failure),
            }
            self.trash
                .take_out(transaction, KIND.as_str(), &id.to_string())
                .await?;

            Ok(())
        })
    }

    pub async fn may_hear_of(&self, project: &str, agent: &Agent) -> Result<bool, ProjectsError> {
        Ok(self.authorizer.may(None, agent, Act::Read, project).await?
            || self
                .authorizer
                .may(None, agent, Act::Restore, project)
                .await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }

    /// Forgets whole the projects deleted before the time given, at most `at_most` of them,
    /// their events and the mark of when they ended. Tells how many it looked at.
    pub async fn forget_ended_projects(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ProjectsError> {
        self.service
            .forget_ended_before(&*self.transactions, before, at_most)
            .await
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ProjectsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(forgotten + access)
        })
    }

    /// The ids of every project the store holds, after `after`, in the order of their ids' bytes,
    /// for the restatement.
    pub async fn project_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<ProjectId>, ProjectsError> {
        let after: Option<ProjectId> = after.map(str::parse).transpose()?;

        self.service.ids_after(after.as_ref(), at_most).await
    }

    /// A project as it stands, deleted or not, for the restatement.
    /// None once its events are forgotten.
    pub async fn standing_of(
        &self,
        project: &str,
    ) -> Result<Option<Standing<Project>>, ProjectsError> {
        self.service.standing_of(&project.parse()?).await
    }

    /// How many projects are catalogued, in the trash or not, to tell how far a rebuild is.
    pub async fn catalogued_count(&self) -> Result<u64, ProjectsError> {
        Ok(self.catalog.count().await?)
    }

    /// The ids of every project catalogued, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<ProjectId>, ProjectsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.catalog.ids_after(after, at_most).await?)
    }

    /// Catalogues a project again from its stream, for a rebuild.
    /// A project whose stream is gone is forgotten.
    pub async fn recatalogue(&self, project: &str) -> Result<(), ProjectsError> {
        let id: ProjectId = project.parse()?;
        let recorded = self.service.standing_of(&id).await?.is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(transaction), &id).await?;
            } else {
                self.catalog
                    .forget(transaction, &id, self.clock.now())
                    .await?;
            }

            Ok::<_, ProjectsError>(())
        })
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        id: &ProjectId,
    ) -> Result<(), ProjectsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self
                .service
                .latest_even_deleted(Some(&mut *transaction), id)
                .await?;
            if standing.state.is_deleted() {
                self.catalog
                    .forget(transaction, id, self.clock.now())
                    .await?;
            } else {
                self.catalog
                    .remember(
                        transaction,
                        &ProjectSummary::of(*id, standing.version, &standing.state),
                    )
                    .await?;
            }

            Ok(())
        })
    }

    /// Refuses a change to a project in the trash as in the trash, before a version asked for is checked:
    /// a version from before the trashing is otherwise refused as out of date, and the project then
    /// read again is not found. Where accounts decide, [`Self::assert_may`] refuses it first.
    async fn assert_not_in_the_trash(&self, id: &ProjectId) -> Result<(), ProjectsError> {
        let project = self.service.latest_even_deleted(None, id).await?.state;
        if project.is_trashed() && !project.is_deleted() {
            return Err(ProjectsError::Events(ServiceError::Refused(
                ProjectError::Trashed,
            )));
        }

        Ok(())
    }

    /// Refuses unless the agent may do the act on the project: a member who may only read it is no owner,
    /// one who may only restore it finds it in the trash, and to anyone else it is not there.
    async fn assert_may(
        &self,
        agent: &Agent,
        act: Act,
        project: &ProjectId,
    ) -> Result<(), ProjectsError> {
        let named = project.to_string();
        match self.authorizer.verdict(None, agent, act, &named).await? {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(ProjectsError::NotAnOwner),
            Verdict::NotThere => {
                if act != Act::Read
                    && self
                        .authorizer
                        .may(None, agent, Act::Restore, &named)
                        .await?
                {
                    return Err(ProjectsError::Events(ServiceError::Refused(
                        ProjectError::Trashed,
                    )));
                }

                Err(service::not_found(project))
            }
        }
    }
}

/// The stored roles decide who may do what.
/// Stores whether a project is in the trash, as reported by its own trashing or restoring at a version.
impl KeepsAccess for ProjectsCore {
    type Refused = ProjectsError;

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
