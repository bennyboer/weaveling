use appearances_contract::IdeaPlacesDTO;
use leptos::prelude::*;

use crate::appearances::model::Place;
use crate::appearances::service as appearance_service;
use crate::ideas::model::{Idea, IdeaId};
use crate::ideas::service as idea_service;
use crate::ideas::working;
use crate::ideas::working::{Ideas, Intent};
use crate::outline::model::{Section, SectionId};
use crate::outline::service as outline_service;
use crate::scenes::followed as scenes_followed;
use crate::scenes::model;
use crate::scenes::model::{SceneId, SceneSummary};
use crate::shared::browser::route;
use crate::shared::networking::asking::Asking;
use crate::shared::networking::live::Subscription;
use crate::shared::networking::problem::Refused;
use crate::speech;
use live_contract::FrameDTO;

type ScenesFollowed = Option<(Subscription, Box<dyn Fn()>)>;

/// One idea as the inspector shows it, whether it came from the address or from a selection on the
/// board: its title, which may be changed, and the sections and scenes it appears in.
/// Built once, it opens each idea inspected, follows where it appears, and follows the sections and
/// scenes of the project so each place has its name.
#[derive(Clone, Copy)]
pub struct IdeaInspector {
    project: Memo<String>,
    refused: Refused,
    inspected: Signal<Option<IdeaId>>,
    ideas: Ideas,
    places: RwSignal<Vec<Place>>,
    sections: RwSignal<Vec<Section>>,
    scenes: RwSignal<Vec<SceneSummary>>,
    asking: Asking,
    opening_idea: Action<IdeaId, ()>,
    asking_places: Action<IdeaId, ()>,
    listing_sections: Action<String, ()>,
    following: StoredValue<Option<Subscription>, LocalStorage>,
    scenes_followed: StoredValue<ScenesFollowed, LocalStorage>,
    gone_to: StoredValue<Option<String>>,
}

impl IdeaInspector {
    /// Inspects a single idea and keeps its own working copy of it.
    pub fn of(project: Memo<String>, inspected: Signal<Option<IdeaId>>) -> Self {
        let refused = Refused::new();
        let ideas = working::copies(move |failure| refused.tell(failure));

        Self::inspecting(project, inspected, ideas, refused)
    }

    /// Inspects an idea that a surrounding view already works on, as the board does with its pool.
    /// Both then show and change the same copy of the idea.
    /// Refusals of changes are shown by the surrounding view, not by the inspector.
    pub fn among(project: Memo<String>, inspected: Signal<Option<IdeaId>>, ideas: Ideas) -> Self {
        Self::inspecting(project, inspected, ideas, Refused::new())
    }

    fn inspecting(
        project: Memo<String>,
        inspected: Signal<Option<IdeaId>>,
        ideas: Ideas,
        refused: Refused,
    ) -> Self {
        let places = RwSignal::new(Vec::<Place>::new());
        let sections = RwSignal::new(Vec::<Section>::new());
        let asking = Asking::new();
        let inspector = Self {
            project,
            refused,
            inspected,
            ideas,
            places,
            sections,
            scenes: RwSignal::new(Vec::new()),
            asking,
            opening_idea: crate::ideas::idea_inspector::opening(ideas, refused),
            asking_places: crate::ideas::idea_inspector::asking_places(
                inspected, places, asking, refused,
            ),
            listing_sections: crate::ideas::idea_inspector::listing_sections(sections, refused),
            following: StoredValue::new_local(None),
            scenes_followed: StoredValue::new_local(None),
            gone_to: StoredValue::new(None),
        };
        inspector.follow_what_is_inspected();
        inspector.list_the_sections();

        inspector
    }

    /// Opens each idea inspected, and follows where it appears; nothing is followed while none is.
    fn follow_what_is_inspected(self) {
        let inspecting = Owner::current().expect("the inspector is drawn inside a view");
        Effect::new(move || match self.inspected.get() {
            Some(asked) => {
                inspecting.with(|| self.follow_the_scenes());
                self.places.set(Vec::new());
                self.opening_idea.dispatch(asked.clone());
                self.following.set_value(Some(Subscription::start(
                    "appearances",
                    &[("idea", asked.to_string().as_str())],
                    move |told| self.heard(told),
                    move || _ = self.asking_places.dispatch(asked.clone()),
                )));
            }
            None => self.following.set_value(None),
        });
    }

    /// Follows the scenes of the project, from the first idea inspected on.
    fn follow_the_scenes(self) {
        if self.scenes_followed.with_value(Option::is_some) {
            return;
        }
        let id = route::project_id(&self.project.get_untracked());
        let scenes = self.scenes;
        let refused = self.refused;
        let (followed, ask) = scenes_followed::follow(
            &id,
            move |listed| _ = scenes.try_set(listed.to_vec()),
            move |summary| scenes.update(|held| model::hold(held, summary.clone())),
            move |gone| scenes.update(|held| model::let_go(held, gone)),
            move |failure| refused.tell(failure),
        );
        self.scenes_followed
            .set_value(Some((followed, Box::new(ask))));
    }

    fn list_the_sections(self) {
        Effect::new(move || {
            self.listing_sections.dispatch(self.project.get());
        });
    }

    /// Takes in where the idea now appears; a place not known yet has the sections and scenes asked anew.
    fn heard(self, told: FrameDTO) {
        let Ok(found) = serde_json::from_value::<IdeaPlacesDTO>(told.event) else {
            return;
        };
        self.asking.next();
        let appearing: Vec<Place> = found
            .places
            .into_iter()
            .map(crate::appearances::model::to_place)
            .collect();
        let unknown = self.sections.with_untracked(|sections| {
            self.scenes.with_untracked(|scenes| {
                crate::ideas::places::any_unknown(&appearing, sections, scenes)
            })
        });
        self.places.set(appearing);
        if unknown {
            self.listing_sections.dispatch(self.project.get_untracked());
            self.scenes_followed
                .with_value(|held| held.as_ref().map(|(_, ask)| ask()));
        }
    }

    pub fn project(self) -> String {
        self.project.get()
    }

    /// Where to go once the idea inspected is deleted, for a page that shows nothing else.
    /// Beside the board nothing is left; the inspector closes once the idea is gone.
    pub fn after_deleting_go_to(self, to: String) {
        self.gone_to.set_value(Some(to));
    }

    pub fn gone_to(self) -> Option<String> {
        self.gone_to.get_value()
    }

    /// What was refused last, shown while it is there.
    pub fn refused(self) -> impl IntoView {
        self.refused.shown()
    }

    pub fn refusals(self) -> Refused {
        self.refused
    }

    pub fn opened(self) -> Option<Idea> {
        self.ideas.shown_one(&self.inspected.get()?)
    }

    pub fn retitle(self, typed: String) {
        if let Some(idea) = self.inspected.get_untracked() {
            self.ideas.intend(&idea, Intent::Retitle { title: typed });
        }
    }

    /// The sections the idea is noted in, each with its title.
    pub fn noting_sections(self) -> Vec<(SectionId, String)> {
        self.sections.with(|sections| {
            self.places.with(|places| {
                crate::ideas::places::sections_named(places, sections, || speech::say("untitled"))
            })
        })
    }

    /// The scenes the idea is linked to, each as it is shown.
    pub fn linking_scenes(self) -> Vec<(SceneId, String)> {
        self.scenes.with(|scenes| {
            self.places.with(|places| {
                crate::ideas::places::scenes_named(places, scenes, || speech::say("untitled"))
            })
        })
    }
}

/// Opens an idea: it is read and taken into the working copies.
fn opening(ideas: Ideas, refused: Refused) -> Action<IdeaId, ()> {
    Action::new_local(move |asked: &IdeaId| {
        let asked = asked.clone();

        async move {
            match idea_service::get(&asked).await {
                Ok(found) => {
                    refused.clear();
                    ideas.take_in(asked, found);
                }
                Err(failure) => refused.tell(failure),
            }
        }
    })
}

/// Asks where an idea appears; only the newest answer about the idea still inspected is taken in.
fn asking_places(
    inspected: Signal<Option<IdeaId>>,
    places: RwSignal<Vec<Place>>,
    asking: Asking,
    refused: Refused,
) -> Action<IdeaId, ()> {
    Action::new_local(move |asked: &IdeaId| {
        let asked = asked.clone();
        let asked_at = asking.next();

        async move {
            let appearing = match appearance_service::of(&asked).await {
                Ok(appearing) => appearing,
                Err(failure) => return refused.tell(failure),
            };
            let still_asked = inspected.try_get_untracked().flatten().as_ref() == Some(&asked);
            if still_asked && asking.is_latest(asked_at) {
                places.set(appearing);
            }
        }
    })
}

/// Lists the sections of the project named by its address.
fn listing_sections(sections: RwSignal<Vec<Section>>, refused: Refused) -> Action<String, ()> {
    Action::new_local(move |segment: &String| {
        let project = route::project_id(segment);

        async move {
            match outline_service::open(&project).await {
                Ok(found) => sections.set(found.sections.placed()),
                Err(failure) => refused.tell(failure),
            }
        }
    })
}
