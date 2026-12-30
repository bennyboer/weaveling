use std::sync::Arc;

use clock::Clock;
use eventsourcing::{
    Agent, AggregateId, EventSourcingService, EventStore, ServiceError, Standing, Version,
};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::details::{BookLanguage, ProjectDescription, ProjectDetails, QuotationMarks};
use crate::error::ProjectsError;
use crate::id::ProjectId;
use crate::name::ProjectName;
use crate::project::{KIND, Project, ProjectCommand, ProjectEvent};

#[derive(Clone)]
pub struct ProjectService {
    events: Arc<EventSourcingService<Project>>,
    clock: Arc<dyn Clock>,
}

impl ProjectService {
    pub fn new(store: Arc<dyn EventStore<ProjectEvent>>, clock: Arc<dyn Clock>) -> Self {
        Self {
            events: Arc::new(EventSourcingService::new(store, clock.clone())),
            clock,
        }
    }

    /// Forgets whole the projects that ended before the time given, at most `at_most` of them,
    /// and tells how many it looked at.
    pub async fn forget_ended_before(
        &self,
        transactions: &dyn Transactions,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ProjectsError> {
        Ok(self
            .events
            .forget_ended_before(transactions, before, at_most)
            .await?)
    }

    pub async fn start(
        &self,
        transaction: &mut Transaction,
        name: &str,
        details: &RawDetails<'_>,
        agent: &Agent,
    ) -> Result<ProjectId, ProjectsError> {
        let id = ProjectId::generate(self.clock.now());

        self.events
            .begin(
                transaction,
                &AggregateId::from(&id),
                ProjectCommand::Start(ProjectName::new(name)?, details.checked()?),
                agent,
            )
            .await?;

        Ok(id)
    }

    pub async fn latest(&self, id: &ProjectId) -> Result<Standing<Project>, ProjectsError> {
        let key = AggregateId::from(id);
        let standing = self.events.latest(None, &key).await?;
        self.assert_neither_deleted_nor_trashed(id, &standing.state)?;

        Ok(standing)
    }

    /// Refuses, as not found, a project that is deleted or lies in the trash.
    fn assert_neither_deleted_nor_trashed(
        &self,
        id: &ProjectId,
        project: &Project,
    ) -> Result<(), ProjectsError> {
        if project.is_deleted() || project.is_trashed() {
            return Err(not_found(id));
        }

        Ok(())
    }

    /// The projects the store holds whose ids come after `after`, at most `at_most` of them,
    /// in the order of their ids' bytes.
    pub async fn ids_after(
        &self,
        after: Option<&ProjectId>,
        at_most: u64,
    ) -> Result<Vec<ProjectId>, ProjectsError> {
        let after = after.map(AggregateId::from);

        self.events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    /// A project as it stands, deleted or not, or none once its events are forgotten.
    pub async fn standing_of(
        &self,
        id: &ProjectId,
    ) -> Result<Option<Standing<Project>>, ProjectsError> {
        Ok(self
            .events
            .latest_if_any(None, &AggregateId::from(id))
            .await?)
    }

    pub async fn latest_even_deleted(
        &self,
        within: Option<&mut Transaction>,
        id: &ProjectId,
    ) -> Result<Standing<Project>, ProjectsError> {
        Ok(self.events.latest(within, &AggregateId::from(id)).await?)
    }

    pub async fn rename(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        name: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, ProjectsError> {
        self.carry_out(
            transaction,
            id,
            ProjectCommand::Rename(ProjectName::new(name)?),
            expected,
            agent,
        )
        .await
    }

    pub async fn change_details(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        details: &RawDetails<'_>,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, ProjectsError> {
        self.carry_out(
            transaction,
            id,
            ProjectCommand::ChangeDetails(details.checked()?),
            expected,
            agent,
        )
        .await
    }

    pub async fn trash(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        until: OffsetDateTime,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, ProjectsError> {
        self.carry_out(
            transaction,
            id,
            ProjectCommand::Trash { until },
            expected,
            agent,
        )
        .await
    }

    pub async fn restore(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        agent: &Agent,
    ) -> Result<Version, ProjectsError> {
        self.carry_out(transaction, id, ProjectCommand::Restore, None, agent)
            .await
    }

    pub async fn delete(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, ProjectsError> {
        self.carry_out(transaction, id, ProjectCommand::Delete, expected, agent)
            .await
    }

    pub async fn delete_abandoned(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
    ) -> Result<Version, ProjectsError> {
        self.carry_out(
            transaction,
            id,
            ProjectCommand::DeleteAbandoned,
            None,
            &Agent::System,
        )
        .await
    }

    async fn carry_out(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        command: ProjectCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Version, ProjectsError> {
        Ok(self
            .events
            .execute_at(
                transaction,
                &AggregateId::from(id),
                expected,
                command,
                agent,
            )
            .await?
            .version)
    }
}

pub fn not_found(id: &ProjectId) -> ProjectsError {
    ProjectsError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(id),
        kind: KIND,
    })
}

#[derive(Default)]
pub struct RawDetails<'a> {
    pub language: Option<&'a str>,
    pub quotation: Option<&'a str>,
    pub description: &'a str,
}

impl RawDetails<'_> {
    fn checked(&self) -> Result<ProjectDetails, ProjectsError> {
        Ok(ProjectDetails {
            language: chosen(self.language).map(BookLanguage::new).transpose()?,
            quotation: chosen(self.quotation)
                .map(QuotationMarks::new)
                .transpose()?,
            description: ProjectDescription::new(self.description)
                .map_err(ProjectsError::InvalidDescription)?,
        })
    }
}

fn chosen(raw: Option<&str>) -> Option<&str> {
    raw.filter(|chosen| !chosen.trim().is_empty())
}
