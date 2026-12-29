use appearances_core::{AppearancesCore, Place, SceneLink};

use inbox::KeptHandler;
use messaging::{Failure, Message};
use scenes_contract::{
    ASSETS_CHANGED, DELETED, IDEA_LINKED, IDEA_UNLINKED, IdeaLinkDTO, RESTORED,
    SceneAssetsChangedDTO, SceneDeletedDTO, SceneRestoredDTO, SceneTrashedDTO, TRASHED,
};
use transactions::Transaction;

pub struct ProjectSceneAppearancesListener {
    appearances: AppearancesCore,
}

impl ProjectSceneAppearancesListener {
    pub fn new(appearances: AppearancesCore) -> Self {
        Self { appearances }
    }

    async fn index(&self, transaction: &mut Transaction, message: &Message) -> Result<(), Failure> {
        match message.routing.to_string().as_str() {
            IDEA_LINKED => {
                let link: IdeaLinkDTO = message.payload_as()?;
                self.appearances
                    .remember_appearance(
                        Some(transaction),
                        &link.idea,
                        &a_scene(link.scene),
                        link.version,
                        crate::projects::project_of(message).as_deref(),
                    )
                    .await?;
            }
            IDEA_UNLINKED => {
                let link: IdeaLinkDTO = message.payload_as()?;
                self.appearances
                    .forget_appearance(
                        Some(transaction),
                        &link.idea,
                        &a_scene(link.scene),
                        link.version,
                    )
                    .await?;
            }
            ASSETS_CHANGED => {
                let changed: SceneAssetsChangedDTO = message.payload_as()?;
                self.appearances
                    .remember_place_assets(
                        Some(transaction),
                        &a_scene(changed.scene),
                        &changed.assets,
                        changed.version,
                        crate::projects::project_of(message).as_deref(),
                    )
                    .await?;
            }
            TRASHED => {
                let trashed: SceneTrashedDTO = message.payload_as()?;
                self.appearances
                    .note_place_trashing(
                        Some(transaction),
                        &a_scene(trashed.scene),
                        true,
                        trashed.version,
                    )
                    .await?;
            }
            RESTORED => {
                let restored: SceneRestoredDTO = message.payload_as()?;
                self.appearances
                    .note_place_trashing(
                        Some(transaction),
                        &a_scene(restored.scene),
                        false,
                        restored.version,
                    )
                    .await?;
            }
            DELETED => {
                let deleted: SceneDeletedDTO = message.payload_as()?;
                self.appearances
                    .forget_place(
                        Some(transaction),
                        &a_scene(deleted.scene),
                        message.occurred_at,
                    )
                    .await?;
            }
            _ => {}
        }

        Ok(())
    }
}

fn a_scene(id: String) -> Place {
    Place::Scene(SceneLink::from(id))
}

#[async_trait::async_trait]
impl KeptHandler for ProjectSceneAppearancesListener {
    const NAME: &'static str = "index-scene-appearances";
    const LISTENS_TO: &'static [&'static str] = &[
        IDEA_LINKED,
        IDEA_UNLINKED,
        ASSETS_CHANGED,
        TRASHED,
        RESTORED,
        DELETED,
    ];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        self.index(transaction, message).await
    }
}
