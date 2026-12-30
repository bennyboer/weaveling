use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use eventsourcing::Version;
use inbox::KeptHandler;
use invitations_core::{HearsProjects, InvitationsCore, ProjectLink};
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use projects_contract::{
    DELETED, ProjectEventDTO, ProjectRestatedDTO, RENAMED, RESTATED, RestatedStandingDTO, STARTED,
};
use projects_support::{CopyRebuilders, ProjectCopy};
use transactions::Transaction;

use crate::sweeping::{SWEEP_PROJECT, SweepProjectDTO};

/// The invitations' copy of the names projects go by, rebuilt by the projects telling every project again.
pub const PROJECT_NAMES: ProjectCopy = ProjectCopy::new(
    "invitation-project-names",
    &[<RememberProjectNamesListener as KeptHandler>::NAME],
    0,
    CopyRebuilders {
        chore: "rebuild-invitation-lists",
        start: "start-invitation-rebuilds",
        finish: "finish-invitation-rebuilds",
    },
);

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
                .invitations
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

impl RememberProjectNamesListener {
    /// Keeps the name of a project told again, or forgets a project told again as deleted.
    async fn take_in_restated(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: ProjectRestatedDTO = message.payload_as()?;
        let project = ProjectLink::from(told.id);

        match told.standing {
            RestatedStandingDTO::Kept { name, .. } => Ok(self
                .invitations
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

    /// Forgets a deleted project, and sweeps the invitations into it.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        message: &Message,
    ) -> Result<(), Failure> {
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
}
