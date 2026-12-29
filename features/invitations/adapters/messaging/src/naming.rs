use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use eventsourcing::Version;
use inbox::KeptHandler;
use invitations_core::{HearsProjects, InvitationsCore, ProjectLink};
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use projects_contract::{DELETED, ProjectEventDTO, RENAMED, RESTORED, STARTED, TRASHED};
use transactions::Transaction;

use crate::sweeping::{SWEEP_PROJECT, SweepProjectDTO};

pub struct RememberProjectNamesListener {
    invitations: InvitationsCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl RememberProjectNamesListener {
    pub fn new(
        invitations: InvitationsCore,
        outbox: Arc<dyn Outbox>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            invitations,
            outbox,
            clock,
        }
    }
}

#[async_trait]
impl KeptHandler for RememberProjectNamesListener {
    const NAME: &'static str = "remember-project-names";
    const LISTENS_TO: &'static [&'static str] = &[STARTED, RENAMED, TRASHED, RESTORED, DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = ProjectLink::from(told.aggregate.id);

        match told.event.body {
            ProjectEventDTO::Started { name } | ProjectEventDTO::Renamed { name } => Ok(self
                .invitations
                .remember_project_name(
                    Some(transaction),
                    project.as_str(),
                    &name,
                    Version::of(told.aggregate.version),
                )
                .await?),
            ProjectEventDTO::Deleted => {
                self.invitations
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
            ProjectEventDTO::Trashed { .. } | ProjectEventDTO::Restored => Ok(self
                .invitations
                .remember_project_trash(
                    Some(transaction),
                    project.as_str(),
                    matches!(told.event.body, ProjectEventDTO::Trashed { .. }),
                    Version::of(told.aggregate.version),
                )
                .await?),
            ProjectEventDTO::DetailsChanged { .. } | ProjectEventDTO::QuotationChanged { .. } => {
                Err("this tells neither a project's name nor that it was deleted".into())
            }
        }
    }
}
