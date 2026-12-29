use eventsourcing::AccountId;
use ideas_contract::IdeaEventDTO;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::context::PROJECT;
use scenes_contract::{SceneDeletedDTO, SceneRestoredDTO, SceneTrashedDTO};
use time::OffsetDateTime;
use transactions::Transaction;
use trash_core::{Kind, Listed, ProjectLink, TrashCore};

const ACCOUNT: &str = "account";

/// Keeps the list of each project's trash, from what ideas and scenes tell of going into the trash,
/// coming back out of it, and being deleted for good.
pub struct ListTheTrashListener {
    trash: TrashCore,
}

impl ListTheTrashListener {
    pub fn new(trash: TrashCore) -> Self {
        Self { trash }
    }

    async fn list(&self, transaction: &mut Transaction, message: &Message) -> Result<(), Failure> {
        match message.routing.to_string().as_str() {
            ideas_contract::TRASHED | ideas_contract::RESTORED | ideas_contract::DISCARDED => {
                self.list_idea(transaction, message).await
            }
            scenes_contract::TRASHED => {
                let trashed: SceneTrashedDTO = message.payload_as()?;
                let listed = Listed {
                    kind: Kind::Scene,
                    id: trashed.scene,
                    project: ProjectLink::from(trashed.project),
                    title: trashed.title,
                    deleted_by: trashed.deleted_by.map(AccountId::from),
                    trashed_at: message.occurred_at,
                    until: until_in(&trashed.until)?,
                };
                Ok(self
                    .trash
                    .remember_trashed(Some(transaction), &listed, trashed.version)
                    .await?)
            }
            scenes_contract::RESTORED => {
                let restored: SceneRestoredDTO = message.payload_as()?;
                Ok(self
                    .trash
                    .remember_restored(
                        Some(transaction),
                        Kind::Scene,
                        &restored.scene,
                        &restored.project,
                        restored.version,
                    )
                    .await?)
            }
            scenes_contract::DELETED => {
                let deleted: SceneDeletedDTO = message.payload_as()?;
                Ok(self
                    .trash
                    .forget(
                        Some(transaction),
                        Kind::Scene,
                        &deleted.scene,
                        message.occurred_at,
                    )
                    .await?)
            }
            _ => Ok(()),
        }
    }

    async fn list_idea(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let published = eventpublishing::published_in::<IdeaEventDTO>(message)?;
        let id = published.aggregate.id;
        let version = published.aggregate.version;
        let project = || {
            published
                .context
                .get(PROJECT)
                .cloned()
                .ok_or("an idea tells not the project it is in")
        };
        match published.event.body {
            IdeaEventDTO::Trashed { title, until } => {
                let listed = Listed {
                    kind: Kind::Idea,
                    id,
                    project: ProjectLink::from(project()?),
                    title,
                    deleted_by: (published.agent.kind == ACCOUNT)
                        .then_some(published.agent.id)
                        .flatten()
                        .map(AccountId::from),
                    trashed_at: message.occurred_at,
                    until: until_in(&until)?,
                };
                self.trash
                    .remember_trashed(Some(transaction), &listed, version)
                    .await?;
            }
            IdeaEventDTO::Restored => {
                self.trash
                    .remember_restored(Some(transaction), Kind::Idea, &id, &project()?, version)
                    .await?;
            }
            IdeaEventDTO::Discarded => {
                self.trash
                    .forget(Some(transaction), Kind::Idea, &id, message.occurred_at)
                    .await?;
            }
            IdeaEventDTO::Captured { .. } | IdeaEventDTO::Retitled { .. } => {}
        }

        Ok(())
    }
}

fn until_in(written: &str) -> Result<OffsetDateTime, Failure> {
    Ok(clock::text::read(written).ok_or("until when a thing stays in the trash is no time")?)
}

#[async_trait::async_trait]
impl KeptHandler for ListTheTrashListener {
    const NAME: &'static str = "list-the-trash";
    const LISTENS_TO: &'static [&'static str] = &[
        ideas_contract::TRASHED,
        ideas_contract::RESTORED,
        ideas_contract::DISCARDED,
        scenes_contract::TRASHED,
        scenes_contract::RESTORED,
        scenes_contract::DELETED,
    ];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        self.list(transaction, message).await
    }
}
