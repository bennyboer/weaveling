use std::sync::Arc;

use async_trait::async_trait;
use blocks_core::{BlocksCore, ProjectLink};
use clock::Clock;
use eventsourcing::Version;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use projects_contract::{
    DELETED, ProjectEventDTO, ProjectRestatedDTO, RENAMED, RESTATED, RestatedStandingDTO, STARTED,
};
use projects_support::{CopyRebuilders, HearsProjects, ProjectCopy};
use transactions::Transaction;

use crate::sweeping::{SWEEP_PROJECT, SweepProjectDTO};

/// The blocks' copy of the names projects go by, rebuilt by the projects telling every project again.
pub const PROJECT_NAMES: ProjectCopy = ProjectCopy::new(
    "block-project-names",
    &[<RememberProjectsListener as KeptHandler>::NAME],
    0,
    CopyRebuilders {
        chore: "rebuild-blocks-lists",
        start: "start-blocks-rebuilds",
        finish: "finish-blocks-rebuilds",
    },
);

/// Keeps the projects blocks may keep out, by their names as they are started and renamed.
/// A project deleted leaves a tombstone, laid when it was deleted,
/// and asks for its blocks to be forgotten, by a sweep of their own.
pub struct RememberProjectsListener {
    blocks: BlocksCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl RememberProjectsListener {
    pub fn new(blocks: BlocksCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            blocks,
            outbox,
            clock,
        }
    }
}

#[async_trait]
impl KeptHandler for RememberProjectsListener {
    const NAME: &'static str = "blocks-remember-projects";
    const LISTENS_TO: &'static [&'static str] = &[STARTED, RENAMED, DELETED, RESTATED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        if message.routing.to_string() == RESTATED {
            return self.take_in_restated(transaction, message).await;
        }
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = ProjectLink::from(told.aggregate.id);

        match told.event.body {
            ProjectEventDTO::Started { name } | ProjectEventDTO::Renamed { name } => Ok(self
                .blocks
                .remember_project_name(
                    Some(transaction),
                    project.as_str(),
                    &name,
                    Version::of(told.aggregate.version),
                )
                .await?),
            ProjectEventDTO::Deleted => self.forget(transaction, &project, message).await,
            ProjectEventDTO::Trashed { .. }
            | ProjectEventDTO::Restored
            | ProjectEventDTO::DetailsChanged { .. }
            | ProjectEventDTO::QuotationChanged { .. } => {
                Err("this tells neither a project's name nor that it was deleted".into())
            }
        }
    }
}

impl RememberProjectsListener {
    /// Keeps a project told again by its name, or forgets one told again as deleted.
    async fn take_in_restated(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: ProjectRestatedDTO = message.payload_as()?;
        let project = ProjectLink::from(told.id);

        match told.standing {
            RestatedStandingDTO::Kept { name, .. } => Ok(self
                .blocks
                .remember_project_name(
                    Some(transaction),
                    project.as_str(),
                    &name,
                    Version::of(told.version),
                )
                .await?),
            RestatedStandingDTO::Deleted => self.forget(transaction, &project, message).await,
        }
    }

    /// Forgets a deleted project, and asks for its blocks to be swept.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        message: &Message,
    ) -> Result<(), Failure> {
        self.blocks
            .forget_project(
                Some(&mut *transaction),
                project.as_str(),
                message.occurred_at,
            )
            .await?;
        self.outbox
            .enqueue_follow_up_within(
                transaction,
                Origin::unversioned(project.as_str(), "project"),
                message,
                SWEEP_PROJECT,
                &SweepProjectDTO {
                    project: project.to_string(),
                },
                self.clock.now(),
            )
            .await?;

        Ok(())
    }
}
