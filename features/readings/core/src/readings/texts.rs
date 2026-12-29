use time::OffsetDateTime;
use transactions::Transaction;

use crate::contents::Block;
use crate::error::ReadingsError;
use crate::link::{ProjectLink, SceneLink};
use crate::readings::ReadingsCore;

impl ReadingsCore {
    /// Keeps a scene's text as the scenes feature told it once it had settled, read at its prose version.
    /// Whoever follows the book of the scene's project is told the new text, if the scenes feature named the project.
    pub async fn remember_scene_text(
        &self,
        within: Option<&mut Transaction>,
        project: Option<&str>,
        scene: &str,
        blocks: &[Block],
        version: u64,
    ) -> Result<(), ReadingsError> {
        let scene = SceneLink::from(scene);

        transactions::joining!(&*self.transactions, within, |transaction| {
            let kept = self
                .scene_texts
                .keep(transaction, &scene, blocks, version)
                .await?;
            if let (true, Some(project)) = (kept, project) {
                self.followers
                    .text_kept(transaction, &ProjectLink::from(project), &scene);
            }

            Ok(())
        })
    }

    /// Notes whether a scene lies in the trash, as the scenes feature told it at the scene's version.
    /// Whoever follows the book of the scene's project is told its sections anew, which leave out the scenes in the trash,
    /// and the text of a scene restored, which they were not told while it lay there.
    pub async fn note_scene_trashing(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        scene: &str,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), ReadingsError> {
        let (project, scene) = (ProjectLink::from(project), SceneLink::from(scene));

        transactions::joining!(&*self.transactions, within, |transaction| {
            let noted = self
                .scene_texts
                .note_trashing(transaction, &scene, in_the_trash, version)
                .await?;
            if noted {
                self.followers.outline_kept(transaction, &project);
            }
            if noted && !in_the_trash {
                self.followers.text_kept(transaction, &project, &scene);
            }

            Ok(())
        })
    }

    /// Forgets the text of a scene that was deleted.
    pub async fn forget_scene_text(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        at: OffsetDateTime,
    ) -> Result<(), ReadingsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.scene_texts
                .forget_scene(transaction, &SceneLink::from(scene), at)
                .await?;

            Ok(())
        })
    }
}
