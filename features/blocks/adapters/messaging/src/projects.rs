use std::sync::Arc;

use async_trait::async_trait;
use blocks_core::{BlocksCore, ProjectLink};
use clock::Clock;
use eventsourcing::Version;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use projects_contract::{DELETED, ProjectEventDTO, RENAMED, STARTED};
use projects_support::HearsProjects;
use transactions::Transaction;

use crate::sweeping::{SWEEP_PROJECT, SweepProjectDTO};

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
    const LISTENS_TO: &'static [&'static str] = &[STARTED, RENAMED, DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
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
            ProjectEventDTO::Deleted => {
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
            ProjectEventDTO::Trashed { .. }
            | ProjectEventDTO::Restored
            | ProjectEventDTO::DetailsChanged { .. }
            | ProjectEventDTO::QuotationChanged { .. } => {
                Err("this tells neither a project's name nor that it was deleted".into())
            }
        }
    }
}
