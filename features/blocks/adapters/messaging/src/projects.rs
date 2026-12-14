use async_trait::async_trait;
use blocks_core::{BlocksCore, ProjectLink};
use eventsourcing::Version;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::{DELETED, ProjectEventDTO, RENAMED, STARTED};
use transacting::Transaction;

/// Keeps the projects blocks may keep out, by their names as they are started and renamed.
/// A project deleted leaves a tombstone, laid when it was deleted.
// TODO G13b2b: a deleted project's blocks forgotten with it
pub struct RememberProjectsListener {
    blocks: BlocksCore,
}

impl RememberProjectsListener {
    pub fn new(blocks: BlocksCore) -> Self {
        Self { blocks }
    }
}

#[async_trait]
impl KeptHandler for RememberProjectsListener {
    const NAME: &'static str = "blocks-remember-projects";
    const LISTENS_TO: &'static [&'static str] = &[STARTED, RENAMED, DELETED];
    const WHEN_REFUSED: &'static str = "A project's start, new name or deletion did not reach the blocks feature. The project may not be blocked yet, may show an old name among the blocks, or may still be blocked after it was deleted.";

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
                    &project,
                    Version::of(told.aggregate.version),
                    &name,
                )
                .await?),
            ProjectEventDTO::Deleted => Ok(self
                .blocks
                .lay_project_tombstone(Some(transaction), &project, message.occurred_at)
                .await?),
            ProjectEventDTO::Trashed { .. }
            | ProjectEventDTO::Restored
            | ProjectEventDTO::DetailsChanged { .. }
            | ProjectEventDTO::QuotationChanged { .. } => {
                Err("this tells neither a project's name nor that it was deleted".into())
            }
        }
    }
}
