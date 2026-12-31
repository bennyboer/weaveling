use std::collections::HashSet;

use leptos::prelude::*;

use crate::scenes::model::{SceneId, SceneSummary};
use crate::writing::structure::Structure;

#[derive(Clone, Copy)]
pub struct LooseScenes {
    listed: RwSignal<Option<Vec<SceneId>>>,
    structure: Structure,
}

impl LooseScenes {
    pub fn of(structure: Structure) -> Self {
        Self {
            listed: RwSignal::new(None),
            structure,
        }
    }

    pub fn remember(self, listed: &[SceneSummary]) {
        self.listed
            .set(Some(listed.iter().map(|scene| scene.id.clone()).collect()));
    }

    /// Takes scenes in, unless they are among them already.
    /// Those that lie in the trash are left out as long as they lie there.
    pub fn include(self, scenes: Vec<SceneId>) {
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
        let in_the_trash = self.structure.in_the_trash();

        self.listed.with(|listed| {
            listed
                .iter()
                .flatten()
                .filter(|scene| !held.contains(scene) && !in_the_trash.was_put(scene))
                .cloned()
                .collect()
        })
    }

    pub fn in_order_untracked(self) -> Vec<SceneId> {
        untrack(|| self.in_order())
    }
}
