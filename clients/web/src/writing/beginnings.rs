use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use leptos::task;
use web_sys::File;

use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;
use crate::scenes::service as scenes;
use crate::shared::networking::problem::Refused;
use crate::writing::history::{History, Step};
use crate::writing::scene_copies::SceneCopies;
use crate::writing::section_steps::SectionStep;
use crate::writing::structure::Structure;
use crate::writing::viewport::Viewport;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pending {
    Scene {
        section: SectionId,
        after: Option<SceneId>,
    },
    Section {
        after: SectionId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unplaced {
    Scene { scene: SceneId, begins: String },
    Section { titled: String },
}

/// An image a new scene carries over from the line it began on:
/// files given there, to be uploaded into it, or an asset the project holds, chosen there.
#[derive(Clone, Debug)]
pub enum CarriedImage {
    Files(Vec<File>),
    Asset(String),
}

/// What a new scene carries over from the line it began on: the words typed there, and the images given there.
#[derive(Clone, Debug, Default)]
pub struct Carried {
    pub words: Option<String>,
    pub images: Vec<CarriedImage>,
}

#[derive(Clone, Copy)]
pub struct Beginnings {
    structure: Structure,
    scenes: SceneCopies,
    viewport: Viewport,
    problems: Refused,
    history: History,
    pending: RwSignal<Option<Pending>>,
    beginning_section: StoredValue<bool>,
    section_words: StoredValue<String>,
    focus_next: StoredValue<Option<SectionId>>,
    opening: RwSignal<HashSet<SectionId>>,
    opening_words: StoredValue<HashMap<SectionId, String>>,
    opening_images: StoredValue<HashMap<SectionId, Vec<CarriedImage>>, LocalStorage>,
    opened: StoredValue<HashMap<SceneId, SectionId>>,
    unplaced: RwSignal<Option<Unplaced>>,
}

impl Beginnings {
    pub fn of(
        structure: Structure,
        scenes: SceneCopies,
        viewport: Viewport,
        problems: Refused,
        history: History,
    ) -> Self {
        Self {
            structure,
            scenes,
            viewport,
            problems,
            history,
            pending: RwSignal::new(None),
            beginning_section: StoredValue::new(false),
            section_words: StoredValue::new(String::new()),
            focus_next: StoredValue::new(None),
            opening: RwSignal::new(HashSet::new()),
            opening_words: StoredValue::new(HashMap::new()),
            opening_images: StoredValue::new_local(HashMap::new()),
            opened: StoredValue::new(HashMap::new()),
            unplaced: RwSignal::new(None),
        }
    }

    pub fn start_pending_scene_after(self, scene: &SceneId) {
        if let Some(section) = untrack(|| self.structure.section_holding(scene)) {
            self.pending.set(Some(Pending::Scene {
                section,
                after: Some(scene.clone()),
            }));
        }
    }

    pub fn start_pending_scene_first_in(self, section: &SectionId) {
        self.pending.set(Some(Pending::Scene {
            section: section.clone(),
            after: None,
        }));
    }

    pub fn start_pending_section_after(self, section: &SectionId) {
        self.pending.set(Some(Pending::Section {
            after: section.clone(),
        }));
    }

    pub fn drop_pending(self, pending: &Pending) {
        if self
            .pending
            .with_untracked(|held| held.as_ref() == Some(pending))
        {
            self.pending.set(None);
        }
    }

    pub fn pending_scene_after(self, scene: &SceneId) -> Option<Pending> {
        self.pending.with(|pending| {
            pending.clone().filter(|held| {
                matches!(held, Pending::Scene { after, .. } if after.as_ref() == Some(scene))
            })
        })
    }

    pub fn pending_scene_first_in(self, section: &SectionId) -> bool {
        self.pending.with(|pending| {
            matches!(
                pending,
                Some(Pending::Scene { section: held, after: None }) if held == section
            )
        })
    }

    pub fn pending_section_below(self, section: &SectionId) -> Option<Pending> {
        let after = self.pending.with(|pending| match pending {
            Some(Pending::Section { after }) => Some(after.clone()),
            _ => None,
        })?;

        (self.structure.end_of_block(&after).as_ref() == Some(section))
            .then_some(Pending::Section { after })
    }

    pub fn begin_section(self, after: Option<SectionId>) {
        let under = after
            .as_ref()
            .and_then(|after| untrack(|| self.structure.parent_of(after)));

        self.begin_section_at(under, after);
    }

    pub fn new_section_at(self, under: Option<SectionId>, after: Option<SectionId>) {
        self.section_words.set_value(String::new());
        self.begin_section_at(under, after);
    }

    fn begin_section_at(self, under: Option<SectionId>, after: Option<SectionId>) {
        if self.beginning_section.get_value() || untrack(|| self.structure.id()).is_none() {
            return;
        }
        self.beginning_section.set_value(true);
        let adding = self
            .structure
            .added(under.clone(), after.clone(), move |section| {
                _ = self.focus_next.try_set_value(Some(section));
                _ = self.pending.try_set(None);
            });

        task::spawn_local(async move {
            let added = adding.await;
            _ = self.beginning_section.try_set_value(false);
            match added {
                Ok(section) => {
                    self.history.took(Step::Section(SectionStep::Added {
                        section: section.clone(),
                        under,
                        after,
                    }));
                    let typed = self.section_words.get_value();
                    if !typed.trim().is_empty() {
                        self.structure.retitle(section, typed.trim().to_owned());
                    }
                }
                Err(failure) => {
                    let gone = after
                        .as_ref()
                        .is_some_and(|after| self.structure.title_of(after).is_none());
                    if !gone {
                        return self.structure.refused(failure);
                    }
                    self.pending.set(None);
                    self.unplaced.set(Some(Unplaced::Section {
                        titled: self.section_words.get_value(),
                    }));
                }
            }
        });
    }

    pub fn section_words_are(self, typed: String) {
        self.section_words.set_value(typed);
    }

    pub fn section_words(self) -> String {
        self.section_words.get_value()
    }

    pub fn takes_focus(self, section: &SectionId) -> bool {
        let wanted = self
            .focus_next
            .with_value(|next| next.as_ref() == Some(section));

        if wanted {
            self.focus_next.set_value(None);
        }

        wanted
    }

    pub fn begin_scene(self, section: SectionId, after: Option<SceneId>) {
        let started = self
            .opening
            .try_update(|opening| opening.insert(section.clone()))
            .unwrap_or(false);
        if !started || untrack(|| self.structure.id()).is_none() {
            return;
        }
        let project = self.structure.project();

        task::spawn_local(async move {
            let made = match scenes::create(&project).await {
                Ok(made) => made,
                Err(failure) => {
                    self.opening.update(|opening| _ = opening.remove(&section));
                    return self.problems.tell(failure);
                }
            };
            self.opened
                .update_value(|opened| _ = opened.insert(made.id.clone(), section.clone()));
            let scene = made.id.clone();
            self.scenes.hold(made);
            self.viewport.bring_near(scene.clone());

            let Err(failure) = self
                .structure
                .brought_back(scene.clone(), section.clone(), after)
                .await
            else {
                return;
            };
            self.opening.update(|opening| _ = opening.remove(&section));
            if self.structure.title_of(&section).is_some() {
                return self.structure.refused(failure);
            }
            let begins = self
                .opening_words
                .with_value(|words| words.get(&section).cloned())
                .unwrap_or_default();
            self.unplaced.set(Some(Unplaced::Scene { scene, begins }));
        });
    }

    pub fn unplaced(self) -> Option<Unplaced> {
        self.unplaced.get()
    }

    pub fn let_unplaced_be_asked(self) {
        self.unplaced.set(None);
    }

    pub fn put_at_the_end(self, unplaced: Unplaced) {
        match unplaced {
            Unplaced::Scene { scene, .. } => {
                if let Some(last) = self.structure.last_section() {
                    let after = self.structure.scenes_of(&last).last().cloned();
                    self.structure.bring_back(scene, last, after);
                }
            }
            Unplaced::Section { .. } => {
                let after = untrack(|| self.structure.top_level()).last().cloned();
                self.begin_section_at(None, after);
            }
        }
    }

    pub fn discard(self, unplaced: Unplaced) {
        match unplaced {
            Unplaced::Scene { scene, .. } => {
                if let Some(section) = self
                    .opened
                    .try_update_value(|opened| opened.remove(&scene))
                    .flatten()
                {
                    self.opening_words
                        .update_value(|words| _ = words.remove(&section));
                    self.opening_images
                        .update_value(|images| _ = images.remove(&section));
                }
                let deleting = self.scenes.deleted(scene);
                task::spawn_local(async move {
                    deleting.await;
                });
            }
            Unplaced::Section { .. } => {}
        }
    }

    pub fn opening_words_are(self, section: SectionId, typed: String) {
        self.opening_words
            .update_value(|words| _ = words.insert(section, typed));
    }

    /// Keeps an image given on the line a scene begins on, for the scene to take in once its editor is there.
    pub fn opening_image_given(self, section: SectionId, given: CarriedImage) {
        self.opening_images
            .update_value(|images| images.entry(section).or_default().push(given));
    }

    /// Returns what a scene just begun carries over from its line, once, if it was begun on one.
    pub fn carried(self, scene: &SceneId) -> Option<Carried> {
        let section = self
            .opened
            .try_update_value(|opened| opened.remove(scene))
            .flatten()?;
        self.opening.update(|opening| _ = opening.remove(&section));
        if self.pending.with_untracked(Option::is_some) {
            self.pending.set(None);
        }

        Some(Carried {
            words: self
                .opening_words
                .try_update_value(|words| words.remove(&section))
                .flatten(),
            images: self
                .opening_images
                .try_update_value(|images| images.remove(&section))
                .flatten()
                .unwrap_or_default(),
        })
    }

    pub fn hands_over(self, section: &SectionId) -> bool {
        let pending_here = self.pending.with(|pending| {
            matches!(pending, Some(Pending::Scene { section: held, .. }) if held == section)
        });

        !pending_here && self.opening.with(|opening| opening.contains(section))
    }
}
