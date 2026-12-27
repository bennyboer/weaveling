use std::collections::HashSet;

use leptos::prelude::*;

use crate::scenes::model::SceneId;
use crate::shared::networking::unsent::Unsent;

#[derive(Clone, Copy)]
pub struct Saving {
    scenes: RwSignal<HashSet<SceneId>>,
    writes: RwSignal<usize>,
    unanswered: StoredValue<Vec<Signal<bool>>>,
}

impl Saving {
    /// Nothing saving yet. While anything does, a reload waits for it.
    pub fn nothing() -> Self {
        let saving = Self {
            scenes: RwSignal::new(HashSet::new()),
            writes: RwSignal::new(0),
            unanswered: StoredValue::new(Vec::new()),
        };
        if let Some(unsent) = use_context::<Unsent>() {
            unsent.while_unsent(Signal::derive(move || saving.is_saving()));
        }

        saving
    }

    pub fn scene_is_saving(self, scene: SceneId, saving: bool) {
        let known = self.scenes.with_untracked(|scenes| scenes.contains(&scene));

        match (saving, known) {
            (true, false) => self.scenes.update(|scenes| _ = scenes.insert(scene)),
            (false, true) => self.scenes.update(|scenes| _ = scenes.remove(&scene)),
            _ => {}
        }
    }

    pub fn is_scene_saving(self, scene: &SceneId) -> bool {
        self.scenes
            .try_with_untracked(|scenes| scenes.contains(scene))
            .unwrap_or(false)
    }

    pub fn let_go_of(self, scene: &SceneId) {
        self.scene_is_saving(scene.clone(), false);
    }

    pub fn write_begun(self) {
        self.writes.update(|writes| *writes += 1);
    }

    pub fn write_done(self) {
        _ = self
            .writes
            .try_update(|writes| *writes = writes.saturating_sub(1));
    }

    /// Shows as saving for as long as `unanswered` says something is still on its way to the server.
    pub fn while_unanswered(self, unanswered: Signal<bool>) {
        self.unanswered.update_value(|held| held.push(unanswered));
    }

    pub fn is_saving(self) -> bool {
        self.writes.get() > 0
            || self.scenes.with(|scenes| !scenes.is_empty())
            || self
                .unanswered
                .try_with_value(|held| held.iter().any(|unanswered| unanswered.get()))
                .unwrap_or(false)
    }
}
