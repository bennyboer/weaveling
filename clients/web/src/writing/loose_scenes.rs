use std::collections::HashSet;

use leptos::prelude::*;
use leptos::task;

use crate::scenes::model::{SceneId, SceneSummary};
use crate::writing::scene_copies::SceneCopies;
use crate::writing::structure::Structure;

#[derive(Clone, Copy)]
pub struct LooseScenes {
    listed: RwSignal<Option<Vec<SceneId>>>,
    /// The scenes deleted here or told gone, kept out when a listing or a summary told late still names them.
    deleted: StoredValue<HashSet<SceneId>>,
    structure: Structure,
    scenes: SceneCopies,
}

impl LooseScenes {
    pub fn of(structure: Structure, scenes: SceneCopies) -> Self {
        Self {
            listed: RwSignal::new(None),
            deleted: StoredValue::new(HashSet::new()),
            structure,
            scenes,
        }
    }

    pub fn delete(self, scene: SceneId) {
        let before = self.listed.get_untracked();
        self.let_go(&scene);
        let deleting = self.scenes.deleted(scene.clone());

        task::spawn_local(async move {
            if !deleting.await {
                _ = self
                    .deleted
                    .try_update_value(|deleted| deleted.remove(&scene));
                _ = self.listed.try_set(before);
            }
        });
    }

    /// Lets go of a scene that is gone, and keeps it out from now on.
    pub fn let_go(self, scene: &SceneId) {
        self.deleted
            .update_value(|deleted| _ = deleted.insert(scene.clone()));
        self.listed.update(|listed| {
            if let Some(listed) = listed {
                listed.retain(|held| held != scene);
            }
        });
    }

    pub fn remember(self, listed: &[SceneSummary]) {
        let kept = self.deleted.with_value(|deleted| {
            listed
                .iter()
                .map(|scene| scene.id.clone())
                .filter(|scene| !deleted.contains(scene))
                .collect()
        });
        self.listed.set(Some(kept));
    }

    pub fn include(self, scenes: Vec<SceneId>) {
        let scenes: Vec<SceneId> = self.deleted.with_value(|deleted| {
            scenes
                .into_iter()
                .filter(|scene| !deleted.contains(scene))
                .collect()
        });
        self.listed.update(|listed| {
            if let Some(listed) = listed {
                for scene in scenes {
                    if !listed.contains(&scene) {
                        let at = listed.partition_point(|held| held.as_str() < scene.as_str());
                        listed.insert(at, scene);
                    }
                }
            }
        });
    }

    pub fn is_known(self) -> bool {
        self.listed.with(Option::is_some)
    }

    pub fn in_order(self) -> Vec<SceneId> {
        let held: HashSet<SceneId> = self.structure.every_scene().into_iter().collect();

        self.listed.with(|listed| {
            listed
                .iter()
                .flatten()
                .filter(|scene| !held.contains(scene))
                .cloned()
                .collect()
        })
    }

    pub fn in_order_untracked(self) -> Vec<SceneId> {
        untrack(|| self.in_order())
    }
}
