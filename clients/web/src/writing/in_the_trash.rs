use std::collections::HashSet;

use leptos::prelude::*;

use crate::outline::model::{Attachment, Outline};
use crate::scenes::model::{SceneId, SceneSummary};
use crate::shared::networking::http::ApiError;
use crate::writing::scene_copies::SceneCopies;

/// The project's scenes that lie in the trash, as the writing view knows them, so that the work
/// and the scenes outside it leave them out. The outline keeps a scene's place while it lies there,
/// so it is back in its place once it is restored.
/// A scene lies in the trash once it was put there here or told gone, until it is restored here or
/// told as it stands again. One the project's listing does not name lies there too, as the listing
/// leaves out what is in the trash, unless a copy of it is held here, as one just made is.
/// Until the listing is known, nothing is known of the trash, and the work is not shown.
#[derive(Clone, Copy)]
pub struct InTheTrash {
    listed: RwSignal<Option<HashSet<SceneId>>>,
    put: RwSignal<HashSet<SceneId>>,
    told_gone: StoredValue<HashSet<SceneId>>,
    scenes: SceneCopies,
}

impl InTheTrash {
    pub fn nothing_known(scenes: SceneCopies) -> Self {
        Self {
            listed: RwSignal::new(None),
            put: RwSignal::new(HashSet::new()),
            told_gone: StoredValue::new(HashSet::new()),
            scenes,
        }
    }

    /// Puts a scene into the trash, leaving it out at once, and takes it back in should that fail.
    /// Tells whether it went in.
    pub fn put_in(self, scene: SceneId) -> impl Future<Output = bool> + 'static {
        _ = self.put.try_update(|put| put.insert(scene.clone()));
        let deleting = self.scenes.deleted(scene.clone());

        async move {
            let gone = deleting.await;
            if !gone {
                self.taken_out(&scene);
            }

            gone
        }
    }

    /// Takes a scene out of the trash again, and back in once the server restored it.
    pub async fn restore(self, scene: SceneId) -> Result<(), ApiError> {
        crate::scenes::service::restore(scene.as_str()).await?;
        self.taken_out(&scene);

        Ok(())
    }

    /// A scene restored here, or one that did not go into the trash after all.
    pub fn taken_out(self, scene: &SceneId) {
        _ = self.put.try_update(|put| put.remove(scene));
        _ = self.told_gone.try_update_value(|gone| gone.remove(scene));
    }

    pub fn told_gone(self, scene: &SceneId) {
        _ = self.put.try_update(|put| put.insert(scene.clone()));
        _ = self
            .told_gone
            .try_update_value(|gone| gone.insert(scene.clone()));
    }

    /// A scene told as it stands. One told gone before was restored meanwhile; one put into the trash
    /// here is told late, and stays left out.
    pub fn told_kept(self, scene: &SceneId) {
        _ = self.listed.try_update(|listed| {
            if let Some(listed) = listed {
                listed.insert(scene.clone());
            }
        });
        let restored = self
            .told_gone
            .try_update_value(|gone| gone.remove(scene))
            .unwrap_or(false);
        if restored {
            _ = self.put.try_update(|put| put.remove(scene));
        }
    }

    /// The project's listing, which leaves out what is in the trash.
    /// A scene told gone that it names was restored meanwhile.
    pub fn listed(self, listed: &[SceneSummary]) {
        let named: HashSet<SceneId> = listed.iter().map(|scene| scene.id.clone()).collect();
        let restored: Vec<SceneId> = self
            .told_gone
            .try_update_value(|gone| {
                let restored = gone.intersection(&named).cloned().collect();
                gone.retain(|scene| !named.contains(scene));
                restored
            })
            .unwrap_or_default();
        _ = self.put.try_update(|put| {
            for scene in &restored {
                put.remove(scene);
            }
        });
        _ = self.listed.try_set(Some(named));
    }

    /// Whether the project's listing arrived. It is followed.
    pub fn is_known(self) -> bool {
        self.listed.with(Option::is_some)
    }

    /// Whether the scene was put into the trash here or told gone. It is followed.
    pub fn was_put(self, scene: &SceneId) -> bool {
        self.put.with(|put| put.contains(scene))
    }

    /// Whether the scene lies in the trash, as far as is known. It is followed.
    pub fn holds(self, scene: &SceneId) -> bool {
        self.was_put(scene)
            || (!self.scenes.is_held(scene)
                && self.listed.with(|listed| {
                    listed
                        .as_ref()
                        .is_some_and(|listed| !listed.contains(scene))
                }))
    }

    /// The work without the scenes that lie in the trash.
    pub fn left_out_of(self, mut work: Outline) -> Outline {
        let lying: Vec<Attachment> = work
            .sections
            .placed()
            .into_iter()
            .flat_map(|placed| placed.attachments)
            .filter(|attached| matches!(attached, Attachment::Scene(scene) if self.holds(scene)))
            .collect();
        for attached in &lying {
            _ = work.sections.detach(attached);
        }

        work
    }
}
