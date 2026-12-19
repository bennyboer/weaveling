use std::collections::HashMap;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::option_cards::OptionCard;
use crate::readings::chosen_to_share::What;
use crate::readings::model::OutlinedSection;
use crate::readings::sharing;
use crate::scenes::model::SceneId;
use crate::speech;

/// The three things that can be shared, each a card to choose.
pub(crate) fn what_to_share(what: RwSignal<What>) -> impl IntoView {
    let options = [
        ("share-whole", "share-whole-hint", What::Book),
        ("share-sections", "share-sections-hint", What::Sections),
        ("share-scenes", "share-scenes-hint", What::Scenes),
    ];

    html::fieldset().class("what option-cards").child((
        html::legend()
            .class("label")
            .child(speech::said("share-what")),
        options
            .into_iter()
            .map(|(label, hint, option)| {
                crate::option_cards::option_card(OptionCard {
                    group: "share-what",
                    chosen: Signal::derive(move || what.get() == option),
                    unavailable: Signal::stored(false),
                    choose: move || what.set(option),
                    named: speech::said(label),
                    hint: speech::said(hint),
                })
            })
            .collect::<Vec<_>>(),
    ))
}

pub(crate) fn sections_to_share(
    sections: LocalResource<Vec<OutlinedSection>>,
    run: RwSignal<Option<(usize, usize)>>,
) -> impl IntoView {
    let in_run = move |at: usize| crate::readings::what_to_share::within(run.get(), at);

    (
        html::ul()
            .class("tree")
            .attr("aria-label", speech::said("share-sections"))
            .child(move || {
                sections.get().map(|held| {
                    held.iter()
                        .enumerate()
                        .map(|(at, outlined)| {
                            html::li()
                                .class(move || if in_run(at) { "in" } else { "" })
                                .style(("--depth", outlined.depth.to_string()))
                                .child(
                                    html::label().child((
                                        html::input()
                                            .r#type("checkbox")
                                            .prop("checked", move || in_run(at))
                                            .on(ev::change, move |_| {
                                                run.update(|chosen| {
                                                    *chosen = sharing::ticked(*chosen, at);
                                                });
                                            }),
                                        html::span().child(outlined.title.clone()),
                                    )),
                                )
                        })
                        .collect::<Vec<_>>()
                })
            }),
        crate::readings::what_to_share::run_hint(
            "share-sections-chosen",
            "share-sections-none",
            run,
        ),
    )
}

/// A row in the list of scenes to choose from: a section's title, which is not ticked itself,
/// or a scene with its place among all scenes in reading order.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SceneRow {
    /// A section's title, and the place of the first scene after it.
    Heading {
        depth: u8,
        title: String,
        next: usize,
    },
    Scene {
        at: usize,
        depth: u8,
        scene: SceneId,
    },
}

/// The rows of the scenes to choose from: each section's title, and under it its scenes, one deeper.
fn scene_rows(sections: &[OutlinedSection]) -> Vec<SceneRow> {
    let mut rows = Vec::new();
    let mut at = 0;
    for outlined in sections {
        rows.push(SceneRow::Heading {
            depth: outlined.depth,
            title: outlined.title.clone(),
            next: at,
        });
        for scene in &outlined.scenes {
            rows.push(SceneRow::Scene {
                at,
                depth: outlined.depth + 1,
                scene: scene.clone(),
            });
            at += 1;
        }
    }

    rows
}

/// Whether a place lies in the run chosen.
fn within(run: Option<(usize, usize)>, at: usize) -> bool {
    run.is_some_and(|(first, last)| first <= at && at <= last)
}

/// The scenes in reading order under their sections, ticked as a run like the sections; a section's title is not ticked itself.
pub(crate) fn scenes_to_share(
    sections: LocalResource<Vec<OutlinedSection>>,
    names: LocalResource<HashMap<SceneId, String>>,
    run: RwSignal<Option<(usize, usize)>>,
) -> impl IntoView {
    (
        html::ul()
            .class("tree")
            .attr("aria-label", speech::said("share-scenes"))
            .child(move || {
                let named = names.get().unwrap_or_default();
                sections.get().map(|held| {
                    crate::readings::what_to_share::scene_rows(&held)
                        .into_iter()
                        .map(|row| match row {
                            SceneRow::Heading { depth, title, next } => {
                                crate::readings::what_to_share::heading_row(depth, title, next, run)
                            }
                            SceneRow::Scene { at, depth, scene } => {
                                let name = named
                                    .get(&scene)
                                    .cloned()
                                    .unwrap_or_else(|| speech::say("scene-empty"));

                                crate::readings::what_to_share::scene_row(at, depth, name, run)
                            }
                        })
                        .collect::<Vec<_>>()
                })
            }),
        crate::readings::what_to_share::run_hint("share-scenes-chosen", "share-scenes-none", run),
    )
}

/// A section's title among the scenes, marked in the run where the scenes before and after it both are.
fn heading_row(
    depth: u8,
    title: String,
    next: usize,
    run: RwSignal<Option<(usize, usize)>>,
) -> AnyView {
    let between = move || next > 0 && within(run.get(), next - 1) && within(run.get(), next);

    html::li()
        .class(move || if between() { "heading in" } else { "heading" })
        .style(("--depth", depth.to_string()))
        .child(title)
        .into_any()
}

fn scene_row(at: usize, depth: u8, name: String, run: RwSignal<Option<(usize, usize)>>) -> AnyView {
    let in_run = move || within(run.get(), at);

    html::li()
        .class(move || if in_run() { "in" } else { "" })
        .style(("--depth", depth.to_string()))
        .child(html::label().child(
            (
                html::input().r#type("checkbox").prop("checked", in_run).on(
                    ev::change,
                    move |_| {
                        run.update(|chosen| *chosen = sharing::ticked(*chosen, at));
                    },
                ),
                html::span().child(name),
            ),
        ))
        .into_any()
}

/// How many sections or scenes are chosen, or that none are.
fn run_hint(
    chosen: &'static str,
    none: &'static str,
    run: RwSignal<Option<(usize, usize)>>,
) -> impl IntoView {
    html::p().class("hint").child(move || match run.get() {
        Some((first, last)) => {
            let mut told = FluentArgs::new();
            told.set("count", last - first + 1);

            speech::say_with_args(chosen, &told)
        }
        None => speech::say(none),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::model::SectionId;

    fn a_section(id: &str, depth: u8, scenes: &[&str]) -> OutlinedSection {
        OutlinedSection {
            section: SectionId::from(id.to_owned()),
            depth,
            title: id.to_uppercase(),
            scenes: scenes
                .iter()
                .map(|scene| SceneId::from((*scene).to_owned()))
                .collect(),
        }
    }

    fn a_work() -> Vec<OutlinedSection> {
        vec![
            a_section("part", 0, &[]),
            a_section("one", 1, &["dawn", "noon"]),
            a_section("two", 1, &["dusk"]),
        ]
    }

    #[test]
    fn the_scenes_are_listed_under_their_sections_with_their_places_in_reading_order() {
        // given: a part with two chapters, holding three scenes between them
        let sections = a_work();

        // when: the rows of scenes to choose from are made
        let rows = scene_rows(&sections);

        // then: each title comes before its scenes, which lie one deeper and are counted on across chapters
        let scene = |id: &str| SceneId::from(id.to_owned());
        assert_eq!(
            rows,
            vec![
                SceneRow::Heading {
                    depth: 0,
                    title: "PART".to_owned(),
                    next: 0
                },
                SceneRow::Heading {
                    depth: 1,
                    title: "ONE".to_owned(),
                    next: 0
                },
                SceneRow::Scene {
                    at: 0,
                    depth: 2,
                    scene: scene("dawn")
                },
                SceneRow::Scene {
                    at: 1,
                    depth: 2,
                    scene: scene("noon")
                },
                SceneRow::Heading {
                    depth: 1,
                    title: "TWO".to_owned(),
                    next: 2
                },
                SceneRow::Scene {
                    at: 2,
                    depth: 2,
                    scene: scene("dusk")
                },
            ]
        );
    }

    #[test]
    fn a_place_lies_in_a_run_from_its_first_to_its_last() {
        // expect: the run's ends and what lies between are in it
        assert!(within(Some((1, 3)), 1));
        assert!(within(Some((1, 3)), 3));
        // and: what lies outside, or no run at all, is not
        assert!(!within(Some((1, 3)), 0));
        assert!(!within(Some((1, 3)), 4));
        assert!(!within(None, 0));
    }
}
