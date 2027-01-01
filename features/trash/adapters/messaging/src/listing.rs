use comments_contract::CommentEventDTO;
use eventsourcing::AccountId;
use ideas_contract::IdeaEventDTO;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::context::PROJECT;
use scenes_contract::{SceneDeletedDTO, SceneRestoredDTO, SceneTrashedDTO};
use time::OffsetDateTime;
use transactions::Transaction;
use trash_core::{Kind, Listed, ProjectLink, TrashCore, Within};

const ACCOUNT: &str = "account";

/// Keeps the list of each project's trash, from what ideas, scenes and comments tell of going into the trash,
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
            ideas_contract::TRASHED | ideas_contract::RESTORED | ideas_contract::DELETED => {
                self.list_idea(transaction, message).await
            }
            comments_contract::TRASHED
            | comments_contract::RESTORED
            | comments_contract::DELETED
            | comments_contract::ERASED => self.list_comment(transaction, message).await,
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
                    private: false,
                    taken_along: 0,
                    within: None,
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
                    private: false,
                    taken_along: 0,
                    within: None,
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
            IdeaEventDTO::Deleted => {
                self.trash
                    .forget(Some(transaction), Kind::Idea, &id, message.occurred_at)
                    .await?;
            }
            IdeaEventDTO::Captured { .. } | IdeaEventDTO::Retitled { .. } => {}
        }

        Ok(())
    }
}

impl ListTheTrashListener {
    /// A comment erased as its writer left is forgotten like one deleted for good, as its title held their words.
    async fn list_comment(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let published = eventpublishing::published_in::<CommentEventDTO>(message)?;
        let id = published.aggregate.id;
        let version = published.aggregate.version;
        let project = || {
            published
                .context
                .get(PROJECT)
                .cloned()
                .ok_or("a comment tells not the project it is in")
        };
        match published.event.body {
            CommentEventDTO::Trashed {
                until,
                title,
                on,
                replies,
                private,
            } => {
                let listed = Listed {
                    kind: Kind::Comment,
                    id,
                    project: ProjectLink::from(project()?),
                    title,
                    deleted_by: (published.agent.kind == ACCOUNT)
                        .then_some(published.agent.id)
                        .flatten()
                        .map(AccountId::from),
                    trashed_at: message.occurred_at,
                    until: until_in(&until)?,
                    private,
                    taken_along: replies,
                    within: on.as_deref().and_then(crate::listing::within_of),
                };
                self.trash
                    .remember_trashed(Some(transaction), &listed, version)
                    .await?;
            }
            CommentEventDTO::Restored => {
                self.trash
                    .remember_restored(Some(transaction), Kind::Comment, &id, &project()?, version)
                    .await?;
            }
            CommentEventDTO::Deleted | CommentEventDTO::Erased => {
                self.trash
                    .forget(Some(transaction), Kind::Comment, &id, message.occurred_at)
                    .await?;
            }
            _ => {}
        }

        Ok(())
    }
}

/// Where a comment lay: what it was given on, named as its kind and id after a colon.
fn within_of(on: &str) -> Option<Within> {
    let (kind, id) = on.split_once(':')?;

    Some(Within {
        kind: kind.to_owned(),
        id: id.to_owned(),
    })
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
        ideas_contract::DELETED,
        scenes_contract::TRASHED,
        scenes_contract::RESTORED,
        scenes_contract::DELETED,
        comments_contract::TRASHED,
        comments_contract::RESTORED,
        comments_contract::DELETED,
        comments_contract::ERASED,
    ];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        self.list(transaction, message).await
    }
}
