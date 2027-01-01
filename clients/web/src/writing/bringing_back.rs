use leptos::html::Input;
use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::outline::model::SectionId;
use crate::scenes::model::{SceneId, SceneSummary};
use crate::scenes::service as scenes;
use crate::shared::components::dialog;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::scene_moves::{Place, SceneMove};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    pub section: SectionId,
    pub after: Option<SceneId>,
}

pub fn bringing_back(desk: WritingDesk) -> impl IntoView {
    move || {
        desk.margin
            .landing()
            .map(|landing| BringingBack::to(landing, desk).view())
    }
}

/// The dialog that brings a scene outside the work back into it, where it is to land.
/// Built once, it asks for the scenes outside the work, and finds among them as the author types.
#[derive(Clone, Copy)]
struct BringingBack {
    landing: StoredValue<Landing>,
    desk: WritingDesk,
    /// The scenes outside the work, once they are there.
    outside: RwSignal<Option<Vec<SceneSummary>>>,
    finding: RwSignal<String>,
    search: NodeRef<Input>,
}

impl BringingBack {
    fn to(landing: Landing, desk: WritingDesk) -> Self {
        let bringing_back = Self {
            landing: StoredValue::new(landing),
            desk,
            outside: RwSignal::new(None),
            finding: RwSignal::new(String::new()),
            search: NodeRef::new(),
        };
        bringing_back.ask_for_the_scenes_outside();
        Effect::new(move || {
            if let Some(field) = bringing_back.search.get() {
                let _ = field.focus();
            }
        });

        bringing_back
    }

    fn ask_for_the_scenes_outside(self) {
        let project = self.desk.structure.project();
        let desk = self.desk;

        task::spawn_local(async move {
            match scenes::in_project(&project).await {
                Ok(all) => {
                    let outside: Vec<SceneSummary> = all
                        .into_iter()
                        .filter(|scene| !untrack(|| desk.structure.holds(&scene.id)))
                        .collect();
                    let _ = self.outside.try_set(Some(outside));
                }
                Err(failure) => {
                    desk.problems.tell(failure);
                    desk.margin.return_to_writing();
                }
            }
        });
    }

    /// The scenes outside the work whose names hold what is being found.
    fn matching(self) -> Vec<SceneSummary> {
        let outside = self.outside.get().unwrap_or_default();

        self.finding
            .with(|finding| matching_among(outside, finding))
    }

    fn any_outside(self) -> bool {
        self.outside
            .with(|outside| outside.as_ref().is_some_and(|outside| !outside.is_empty()))
    }

    fn choose(self, scene: SceneId) {
        let landing = self.landing.get_value();
        self.desk.margin.return_to_writing();
        let to = Place {
            section: landing.section,
            after: landing.after,
        };
        let brought = SceneMove::to(self.desk.structure, scene, Some(to));
        crate::writing::scene_moves::moved(self.desk, vec![brought]);
    }

    fn leave(self) {
        self.desk.margin.return_to_writing();
    }

    fn view(self) -> impl IntoView {
        dialog::modal(
            Signal::derive(speech::said("bring-back")),
            "",
            move || self.leave(),
            (
                move || match self
                    .outside
                    .with(|outside| outside.as_ref().map(Vec::is_empty))
                {
                    None => said("looking"),
                    Some(true) => said("bring-back-none"),
                    Some(false) => self.finder().into_any(),
                },
                move || self.choices(),
                html::div().class("dialog-actions").child(
                    html::button()
                        .on(ev::click, move |_| self.leave())
                        .child(speech::said("cancel")),
                ),
            ),
        )
    }

    /// What it says, and the field to find a scene in; Enter brings back the first that matches.
    fn finder(self) -> impl IntoView {
        (
            html::p().child(speech::said("bring-back-told")),
            html::input()
                .r#type("search")
                .attr("aria-label", speech::said("bring-back-find"))
                .attr("placeholder", speech::said("bring-back-find"))
                .node_ref(self.search)
                .on(ev::input, move |event| {
                    self.finding.set(event_target_value(&event));
                })
                .on(ev::keydown, move |event| {
                    if event.key() == "Enter"
                        && let Some(first) = untrack(|| self.matching()).into_iter().next()
                    {
                        event.prevent_default();
                        self.choose(first.id);
                    }
                }),
        )
    }

    fn choices(self) -> AnyView {
        let found = self.matching();
        if !self.any_outside() {
            return ().into_any();
        }
        if found.is_empty() {
            return said("bring-back-no-match");
        }

        html::ul()
            .class("choices")
            .attr("aria-label", speech::said("outline-scenes-waiting"))
            .child(
                found
                    .into_iter()
                    .map(|scene| self.choice(scene))
                    .collect::<Vec<_>>(),
            )
            .into_any()
    }

    fn choice(self, scene: SceneSummary) -> impl IntoView {
        let shown = scene.shown_as();
        let chosen = StoredValue::new(scene.id);

        html::li().child(
            html::button()
                .class("choice")
                .on(ev::click, move |_| self.choose(chosen.get_value()))
                .child(shown),
        )
    }
}

fn said(message: &'static str) -> AnyView {
    html::p()
        .class("empty")
        .child(speech::said(message))
        .into_any()
}

/// The scenes whose names hold what is wanted, whatever its case and the spaces around it.
fn matching_among(scenes: Vec<SceneSummary>, wanted: &str) -> Vec<SceneSummary> {
    let wanted = wanted.trim().to_lowercase();

    scenes
        .into_iter()
        .filter(|scene| scene.shown_as().to_lowercase().contains(&wanted))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titled(id: &str, title: &str) -> SceneSummary {
        SceneSummary {
            id: SceneId::from(id.to_string()),
            title: title.to_owned(),
            opening: String::new(),
        }
    }

    #[test]
    fn the_scenes_matching_are_those_whose_names_hold_what_is_wanted() {
        // given:
        let scenes = vec![titled("one", "The Harbour"), titled("two", "Night Train")];

        // when:
        let matching = matching_among(scenes, "  harb ");

        // then: only the harbour matches, whatever the case and the spaces
        assert_eq!(matching, vec![titled("one", "The Harbour")]);
    }

    #[test]
    fn nothing_wanted_matches_every_scene() {
        // given:
        let scenes = vec![titled("one", "The Harbour"), titled("two", "Night Train")];

        // when:
        let matching = matching_among(scenes.clone(), "");

        // then:
        assert_eq!(matching, scenes);
    }
}
