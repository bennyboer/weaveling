use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::context::PROJECT;
use readings_core::ReadingsCore;
use scenes_contract::{
    DELETED, RESTORED, SceneDeletedDTO, SceneRestoredDTO, SceneTextStateDTO, SceneTrashedDTO,
    TEXT_STATE_CHANGED, TRASHED,
};
use transactions::Transaction;

use crate::transformer;

pub struct KeepSceneTextsListener {
    readings: ReadingsCore,
}

impl KeepSceneTextsListener {
    pub fn new(readings: ReadingsCore) -> Self {
        Self { readings }
    }

    async fn keep(&self, transaction: &mut Transaction, message: &Message) -> Result<(), Failure> {
        match message.routing.to_string().as_str() {
            TEXT_STATE_CHANGED => {
                let told: SceneTextStateDTO = message.payload_as()?;
                self.readings
                    .remember_scene_text(
                        Some(transaction),
                        eventpublishing::context_in(message).get(PROJECT),
                        &told.scene,
                        &transformer::to_blocks(&told.blocks),
                        told.version,
                    )
                    .await?;
            }
            TRASHED => {
                let trashed: SceneTrashedDTO = message.payload_as()?;
                self.readings
                    .note_scene_trashing(
                        Some(transaction),
                        &trashed.project,
                        &trashed.scene,
                        true,
                        trashed.version,
                    )
                    .await?;
            }
            RESTORED => {
                let restored: SceneRestoredDTO = message.payload_as()?;
                self.readings
                    .note_scene_trashing(
                        Some(transaction),
                        &restored.project,
                        &restored.scene,
                        false,
                        restored.version,
                    )
                    .await?;
            }
            DELETED => {
                let deleted: SceneDeletedDTO = message.payload_as()?;
                self.readings
                    .forget_scene_text(Some(transaction), &deleted.scene, message.occurred_at)
                    .await?;
            }
            _ => {}
        }

        Ok(())
    }
}

#[async_trait::async_trait]
impl KeptHandler for KeepSceneTextsListener {
    const NAME: &'static str = "readings-keep-scene-texts";
    const LISTENS_TO: &'static [&'static str] = &[TEXT_STATE_CHANGED, TRASHED, RESTORED, DELETED];
    const TAKES_IN_TOGETHER: bool = true;

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        self.keep(transaction, message).await
    }

    /// Keeps only the newest text of each scene among those that waited together.
    async fn take_in_all(
        &self,
        transaction: &mut Transaction,
        messages: &[&Message],
    ) -> Result<(), Failure> {
        for message in messaging::without_the_superseded(messages, text_state_of) {
            self.keep(transaction, message).await?;
        }

        Ok(())
    }
}

/// Which scene a text state is of, and at which version.
fn text_state_of(message: &Message) -> Option<(String, u64)> {
    if message.routing.to_string() != TEXT_STATE_CHANGED {
        return None;
    }

    message
        .payload_as::<SceneTextStateDTO>()
        .ok()
        .map(|told| (told.scene, told.version))
}
