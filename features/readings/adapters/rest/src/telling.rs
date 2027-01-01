use std::sync::Arc;

use live::Teller;
use readings_contract::WorkChangeDTO;
use readings_core::{KnownSceneTexts, KnownWorks, ProjectLink, SceneLink, WorkFollowers};
use transactions::Transaction;

use crate::WorkChanges;
use crate::transformer;

/// Tells whoever follows a project's live work each piece that was kept, once it is committed.
/// The piece is read back from the catalog then, so a telling read before a newer change is told before it.
pub struct TellingFollowers {
    works: Arc<dyn KnownWorks>,
    scene_texts: Arc<dyn KnownSceneTexts>,
    teller: Arc<Teller<WorkChanges>>,
}

impl TellingFollowers {
    pub fn new(
        works: Arc<dyn KnownWorks>,
        scene_texts: Arc<dyn KnownSceneTexts>,
        teller: Teller<WorkChanges>,
    ) -> Self {
        Self {
            works,
            scene_texts,
            teller: Arc::new(teller),
        }
    }
}

impl WorkFollowers for TellingFollowers {
    fn text_kept(&self, transaction: &mut Transaction, project: &ProjectLink, scene: &SceneLink) {
        let (texts, teller) = (self.scene_texts.clone(), self.teller.clone());
        let (project, scene) = (project.clone(), scene.clone());

        transaction.after_commit(async move {
            teller
                .tell_latest(WorkChanges(project.clone()), project.as_str(), async {
                    let asked = std::slice::from_ref(&scene);
                    let in_the_trash = texts.in_the_trash_among(asked).await.ok()?;
                    if in_the_trash.contains(&scene) {
                        return None;
                    }
                    let mut kept = texts.texts_of(asked).await.ok()?;

                    kept.remove(&scene).map(|blocks| WorkChangeDTO::Text {
                        scene: scene.to_string(),
                        blocks: transformer::to_blocks_dto(&blocks),
                    })
                })
                .await;
        });
    }

    fn outline_kept(&self, transaction: &mut Transaction, project: &ProjectLink) {
        let (outlines, texts, teller, project) = (
            self.works.clone(),
            self.scene_texts.clone(),
            self.teller.clone(),
            project.clone(),
        );

        transaction.after_commit(async move {
            teller
                .tell_latest(WorkChanges(project.clone()), project.as_str(), async {
                    let work = outlines.outline_of(&project).await.ok().flatten()?;
                    let in_the_trash = texts.in_the_trash_among(&work.scenes()).await.ok()?;

                    Some(WorkChangeDTO::Outline {
                        sections: work
                            .leaving_out(&in_the_trash)
                            .sections
                            .iter()
                            .map(transformer::to_outlined_section_dto)
                            .collect(),
                    })
                })
                .await;
        });
    }

    fn title_kept(&self, transaction: &mut Transaction, project: &ProjectLink) {
        let (outlines, teller, project) =
            (self.works.clone(), self.teller.clone(), project.clone());

        transaction.after_commit(async move {
            teller
                .tell_latest(WorkChanges(project.clone()), project.as_str(), async {
                    outlines
                        .outline_of(&project)
                        .await
                        .ok()
                        .flatten()
                        .map(|work| WorkChangeDTO::Title { title: work.title })
                })
                .await;
        });
    }
}
