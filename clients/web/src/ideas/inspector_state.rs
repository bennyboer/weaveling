use appearances_contract::IdeaPlacesDTO;
use leptos::prelude::*;

use crate::appearances::model::Place;
use crate::appearances::service as appearance_service;
use crate::asking::Asking;
use crate::ideas::model::{Idea, IdeaId};
use crate::ideas::service as idea_service;
use crate::ideas::working;
use crate::ideas::working::{Ideas, Intent};
use crate::live::Subscription;
use crate::outline::model::{Section, SectionId};
use crate::outline::service as outline_service;
use crate::problem::Refused;
use crate::route;
use crate::scenes::followed as scenes_followed;
use crate::scenes::model;
use crate::scenes::model::{SceneId, SceneSummary};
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
            opening_idea: crate::ideas::inspector_state::opening(ideas, refused),
            asking_places: crate::ideas::inspector_state::asking_places(
                inspected, places, asking, refused,
            ),
            listing_sections: crate::ideas::inspector_state::listing_sections(sections, refused),
            following: StoredValue::new_local(None),
            scenes_followed: StoredValue::new_local(None),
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
        let appearing: Vec<Place> = found.places.into_iter().map(Place::from).collect();
        let unknown = self.sections.with_untracked(|sections| {
            self.scenes.with_untracked(|scenes| {
                crate::ideas::inspector_state::any_unknown(&appearing, sections, scenes)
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

    /// What was refused last, shown while it is there.
    pub fn refused(self) -> impl IntoView {
        self.refused.shown()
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
                crate::ideas::inspector_state::sections_named(places, sections, || {
                    speech::say("untitled")
                })
            })
        })
    }

    /// The scenes the idea is linked to, each as it is shown.
    pub fn linking_scenes(self) -> Vec<(SceneId, String)> {
        self.scenes.with(|scenes| {
            self.places.with(|places| {
                crate::ideas::inspector_state::scenes_named(places, scenes, || {
                    speech::say("untitled")
                })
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
            let still_asked = inspected.get_untracked().as_ref() == Some(&asked);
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
                Ok(found) => sections.set(found.sections),
                Err(failure) => refused.tell(failure),
            }
        }
    })
}

/// Whether any of the places is a section or a scene not known yet.
fn any_unknown(places: &[Place], sections: &[Section], scenes: &[SceneSummary]) -> bool {
    places.iter().any(|place| match place {
        Place::Section(id) => sections.iter().all(|section| &section.id != id),
        Place::Scene(id) => scenes.iter().all(|scene| &scene.id != id),
    })
}

/// The sections among the places, each with its title; one untitled or not known is called `untitled`.
fn sections_named(
    places: &[Place],
    sections: &[Section],
    untitled: impl Fn() -> String,
) -> Vec<(SectionId, String)> {
    places
        .iter()
        .filter_map(|place| match place {
            Place::Section(id) => Some(id.clone()),
            Place::Scene(_) => None,
        })
        .map(|id| {
            let named = sections
                .iter()
                .find(|section| section.id == id)
                .map(|section| section.title.clone())
                .filter(|title| !title.is_empty())
                .unwrap_or_else(&untitled);

            (id, named)
        })
        .collect()
}

/// The scenes among the places, each as it is shown; one not known is called `untitled`.
fn scenes_named(
    places: &[Place],
    scenes: &[SceneSummary],
    untitled: impl Fn() -> String,
) -> Vec<(SceneId, String)> {
    places
        .iter()
        .filter_map(|place| match place {
            Place::Scene(id) => Some(id.clone()),
            Place::Section(_) => None,
        })
        .map(|id| {
            let named = scenes
                .iter()
                .find(|scene| scene.id == id)
                .map(SceneSummary::shown_as)
                .unwrap_or_else(&untitled);

            (id, named)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_section(id: &str, title: &str) -> Section {
        Section {
            id: SectionId::from(id.to_owned()),
            parent: None,
            title: title.to_owned(),
            attachments: Vec::new(),
        }
    }

    fn a_scene(id: &str, title: &str) -> SceneSummary {
        SceneSummary {
            id: SceneId::from(id.to_owned()),
            title: title.to_owned(),
            opening: String::new(),
        }
    }

    fn in_section(id: &str) -> Place {
        Place::Section(SectionId::from(id.to_owned()))
    }

    fn in_scene(id: &str) -> Place {
        Place::Scene(SceneId::from(id.to_owned()))
    }

    fn untitled() -> String {
        "untitled".to_owned()
    }

    #[test]
    fn a_place_not_known_yet_is_told_apart() {
        // given: one section and one scene known
        let sections = [a_section("section_1", "Warp")];
        let scenes = [a_scene("scene_1", "Weft")];

        // expect: places among them are all known
        assert!(!crate::ideas::inspector_state::any_unknown(
            &[in_section("section_1"), in_scene("scene_1")],
            &sections,
            &scenes
        ));
        // and: a section or a scene not among them is not
        assert!(crate::ideas::inspector_state::any_unknown(
            &[in_section("section_2")],
            &sections,
            &scenes
        ));
        assert!(crate::ideas::inspector_state::any_unknown(
            &[in_scene("scene_2")],
            &sections,
            &scenes
        ));
    }

    #[test]
    fn the_sections_noted_in_are_named_by_their_titles() {
        // given: places in two sections and a scene, one section untitled
        let places = [
            in_section("section_1"),
            in_scene("scene_1"),
            in_section("section_2"),
            in_section("section_3"),
        ];
        let sections = [a_section("section_1", "Warp"), a_section("section_2", "")];

        // when: the sections are named
        let named = crate::ideas::inspector_state::sections_named(&places, &sections, untitled);

        // then: each section is there in order, one untitled or not known called untitled
        assert_eq!(
            named,
            vec![
                (SectionId::from("section_1".to_owned()), "Warp".to_owned()),
                (SectionId::from("section_2".to_owned()), untitled()),
                (SectionId::from("section_3".to_owned()), untitled()),
            ]
        );
    }

    #[test]
    fn the_scenes_linked_to_are_named_as_they_are_shown() {
        // given: places in two scenes and a section, one scene not known
        let places = [
            in_scene("scene_1"),
            in_section("section_1"),
            in_scene("scene_2"),
        ];
        let scenes = [a_scene("scene_1", "Weft")];

        // when: the scenes are named
        let named = crate::ideas::inspector_state::scenes_named(&places, &scenes, untitled);

        // then: each scene is there in order, one not known called untitled
        assert_eq!(
            named,
            vec![
                (SceneId::from("scene_1".to_owned()), "Weft".to_owned()),
                (SceneId::from("scene_2".to_owned()), untitled()),
            ]
        );
    }
}
