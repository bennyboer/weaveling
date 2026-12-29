use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::context::PROJECT;
use scenes_contract::{
    CREATED, DELETED, OPENING_CHANGED, OpeningChangedDTO, RESTORED, RETITLED, SceneCreatedDTO,
    SceneDeletedDTO, SceneRestoredDTO, SceneRetitledDTO, SceneTrashedDTO, TRASHED,
};
use scenes_core::ScenesCore;
use transactions::Transaction;

pub struct CatalogueScenesListener {
    scenes: ScenesCore,
}

impl CatalogueScenesListener {
    pub fn new(scenes: ScenesCore) -> Self {
        Self { scenes }
    }

    async fn catalogue(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        match message.routing.to_string().as_str() {
            CREATED => {
                let created: SceneCreatedDTO = message.payload_as()?;
                self.scenes
                    .catalogue_scene(Some(transaction), &created.scene, &created.project)
                    .await?;
            }
            RETITLED => {
                let retitled: SceneRetitledDTO = message.payload_as()?;
                self.scenes
                    .catalogue_title(
                        Some(transaction),
                        &retitled.scene,
                        &retitled.project,
                        &retitled.title,
                        retitled.version,
                    )
                    .await?;
            }
            OPENING_CHANGED => {
                let opened: OpeningChangedDTO = message.payload_as()?;
                self.scenes
                    .catalogue_opening(
                        Some(transaction),
                        &opened.scene,
                        &opened.project,
                        &opened.opening,
                        opened.version,
                    )
                    .await?;
            }
            TRASHED => {
                let trashed: SceneTrashedDTO = message.payload_as()?;
                self.scenes
                    .catalogue_trashing(
                        Some(transaction),
                        &trashed.scene,
                        &trashed.project,
                        true,
                        trashed.version,
                    )
                    .await?;
            }
            RESTORED => {
                let restored: SceneRestoredDTO = message.payload_as()?;
                self.scenes
                    .catalogue_trashing(
                        Some(transaction),
                        &restored.scene,
                        &restored.project,
                        false,
                        restored.version,
                    )
                    .await?;
            }
            DELETED => {
                let deleted: SceneDeletedDTO = message.payload_as()?;
                let project = eventpublishing::context_in(message)
                    .get(PROJECT)
                    .map(str::to_owned)
                    .ok_or("a deleted scene tells not the project it was in")?;
                self.scenes
                    .forget_scene(
                        Some(transaction),
                        &deleted.scene,
                        &project,
                        message.occurred_at,
                    )
                    .await?;
            }
            _ => {}
        }

        Ok(())
    }
}

#[async_trait::async_trait]
impl KeptHandler for CatalogueScenesListener {
    const NAME: &'static str = "catalogue-scene";
    const LISTENS_TO: &'static [&'static str] = &[
        CREATED,
        RETITLED,
        OPENING_CHANGED,
        TRASHED,
        RESTORED,
        DELETED,
    ];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        self.catalogue(transaction, message).await
    }
}
