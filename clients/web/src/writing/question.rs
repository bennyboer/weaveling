use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;
use crate::shared::components::dialog;
use crate::speech;
use crate::writing::beginnings::Unplaced;
use crate::writing::desk::WritingDesk;
use crate::writing::heading::KeptTitle;
use crate::writing::side::Side;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Question {
    DeleteScene(SceneId),
    RemoveSection(SectionId),
    RemoveChosen {
        scenes: Vec<SceneId>,
        sections: Vec<SectionId>,
    },
    RemovedMeanwhile {
        title: String,
        scene: SceneId,
    },
    PlaceGone(Unplaced),
    RenamedMeanwhile(RenamedTitles),
}

/// The two titles of a section renamed meanwhile: the author's own, and the one told,
/// with the title the heading keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenamedTitles {
    pub section: SectionId,
    pub mine: String,
    pub theirs: String,
    pub kept: KeptTitle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Confirmed,
    TakenOut,
    DeletedForGood,
    KeptMine,
    TakenTheirs,
    ShownElsewhere,
    PutAtTheEnd,
    Discarded,
}

pub fn asking(desk: WritingDesk) -> impl IntoView {
    let navigate = StoredValue::new_local(hooks::use_navigate());
    Effect::new(move || {
        if let Some(unplaced) = desk.beginnings.unplaced() {
            desk.beginnings.let_unplaced_be_asked();
            desk.margin.ask(Question::PlaceGone(unplaced));
        }
    });

    move || {
        desk.margin.asking().map(|question| {
            let (title, told) = worded(&question, desk);
            let question = StoredValue::new(question);
            let choices = untrack(|| question.with_value(|question| offered(question, desk)));
            let cancel = move || desk.margin.return_to_writing();
            let way_back = untrack(|| question.with_value(way_back));
            let closable = way_back.is_some();
            let body = (
                html::p().child(told),
                html::div().class("dialog-actions").child((
                    way_back.map(|way_back| {
                        html::button()
                            .on(ev::click, move |_| cancel())
                            .child(speech::said(way_back))
                    }),
                    choices
                        .into_iter()
                        .map(|(label, answer)| {
                            html::button()
                                .class(("danger", answer == Answer::DeletedForGood))
                                .on(ev::click, move |_| {
                                    desk.margin.return_to_writing();
                                    answered(question.get_value(), answer, desk, |to| {
                                        navigate.with_value(|navigate| {
                                            navigate(to, NavigateOptions::default())
                                        })
                                    });
                                })
                                .child(speech::said(label))
                        })
                        .collect::<Vec<_>>(),
                )),
            );

            if closable {
                dialog::modal(speech::say(title), "", cancel, body).into_any()
            } else {
                dialog::unclosable(speech::say(title), "", body).into_any()
            }
        })
    }
}

/// Whether writing may be returned to, leaving what is asked: not from a question with no way back.
pub fn may_be_left(desk: WritingDesk) -> bool {
    desk.margin
        .asked_untracked()
        .is_none_or(|question| crate::writing::question::way_back(&question).is_some())
}

fn way_back(question: &Question) -> Option<&'static str> {
    match question {
        Question::RemovedMeanwhile { .. } => Some("asked-keep-writing"),
        Question::PlaceGone(_) => None,
        _ => Some("cancel"),
    }
}

fn loose_and_at(scene: &SceneId) -> String {
    let path = window().location().pathname().unwrap_or_default();
    let book = path.trim_end_matches('/').trim_end_matches("/loose");

    format!("{book}/loose?scene={scene}")
}

fn offered(question: &Question, desk: WritingDesk) -> Vec<(&'static str, Answer)> {
    match question {
        Question::DeleteScene(_) => vec![("answer-delete", Answer::DeletedForGood)],
        Question::RemoveSection(_) => vec![("answer-remove", Answer::Confirmed)],
        Question::RemovedMeanwhile { .. } => vec![("answer-show-it", Answer::ShownElsewhere)],
        Question::PlaceGone(_) => vec![
            ("answer-discard", Answer::Discarded),
            ("answer-put-at-end", Answer::PutAtTheEnd),
        ],
        Question::RenamedMeanwhile(_) => vec![
            ("renamed-meanwhile-theirs", Answer::TakenTheirs),
            ("renamed-meanwhile-mine", Answer::KeptMine),
        ],
        Question::RemoveChosen { .. } => match desk.side {
            Side::Book => vec![
                ("answer-take-out", Answer::TakenOut),
                ("answer-delete-for-good", Answer::DeletedForGood),
            ],
            Side::Loose => vec![("answer-delete-for-good", Answer::DeletedForGood)],
        },
    }
}

fn worded(question: &Question, desk: WritingDesk) -> (&'static str, String) {
    match question {
        Question::DeleteScene(scene) => {
            let shown = untrack(|| desk.labels.of_scene(scene)).shown;
            let told = match shown.trim() {
                "" => speech::say("asked-delete-scene-told-unnamed"),
                shown => speech::say_with("asked-delete-scene-told", &[("scene", shown.into())]),
            };

            ("asked-delete-scene", told)
        }
        Question::RemovedMeanwhile { title, scene } => (
            "removed-meanwhile",
            removed_meanwhile_told(title, scene, desk),
        ),
        Question::PlaceGone(Unplaced::Scene { begins, .. }) => (
            "place-gone",
            speech::say_with("place-gone-scene", &[("begins", begins.trim().into())]),
        ),
        Question::PlaceGone(Unplaced::Section { titled }) => (
            "place-gone",
            speech::say_with("place-gone-section", &[("section", titled.trim().into())]),
        ),
        Question::RenamedMeanwhile(RenamedTitles { mine, theirs, .. }) => (
            "renamed-meanwhile",
            speech::say_with(
                "renamed-meanwhile-heading-told",
                &[
                    ("theirs", theirs.as_str().into()),
                    ("mine", mine.as_str().into()),
                ],
            ),
        ),
        Question::RemoveSection(_) => (
            "asked-remove-section",
            speech::say("asked-remove-section-told"),
        ),
        Question::RemoveChosen { scenes, sections } => {
            let told = chosen_told(scenes.len(), sections.len(), desk.side)
                .into_iter()
                .map(|sentence| {
                    speech::say_with(
                        sentence,
                        &[
                            ("scenes", scenes.len().into()),
                            ("sections", sections.len().into()),
                        ],
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");

            ("asked-remove-chosen", told)
        }
    }
}

fn removed_meanwhile_told(title: &str, scene: &SceneId, desk: WritingDesk) -> String {
    let shown = untrack(|| desk.labels.of_scene(scene)).shown;
    match shown.trim() {
        "" => speech::say_with(
            "removed-meanwhile-told-unnamed",
            &[("section", title.trim().into())],
        ),
        shown => speech::say_with(
            "removed-meanwhile-told",
            &[("section", title.trim().into()), ("scene", shown.into())],
        ),
    }
}

/// The sentences that tell what removing the chosen scenes and sections does: what is chosen,
/// that a section goes whole, and the ways out on this side.
fn chosen_told(scenes: usize, sections: usize, side: Side) -> Vec<&'static str> {
    let counted = match (scenes == 0, sections == 0) {
        (false, true) => "chosen-scenes",
        (true, false) => "chosen-sections",
        _ => "chosen-both",
    };
    let ways = match side {
        Side::Book => "chosen-ways-book",
        Side::Loose => "chosen-ways-loose",
    };

    [
        Some(counted),
        (sections > 0).then_some("chosen-whole"),
        Some(ways),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn answered(question: Question, answer: Answer, desk: WritingDesk, go_to: impl Fn(&str)) {
    match question {
        Question::DeleteScene(scene) => match desk.side {
            Side::Book => desk.structure.delete(scene),
            Side::Loose => desk.loose.delete(scene),
        },
        Question::RemovedMeanwhile { scene, .. } => go_to(&loose_and_at(&scene)),
        Question::PlaceGone(unplaced) => match answer {
            Answer::PutAtTheEnd => desk.beginnings.put_at_the_end(unplaced),
            _ => desk.beginnings.discard(unplaced),
        },
        Question::RenamedMeanwhile(titles) => renamed(titles, answer, desk),
        Question::RemoveSection(section) => {
            desk.loose
                .include(untrack(|| desk.structure.scenes_within(&section)));
            desk.structure.remove(section);
        }
        Question::RemoveChosen { scenes, sections } => {
            removed_chosen(scenes, sections, answer, desk);
        }
    }
}

/// The title kept where it was renamed meanwhile: the author's own, saved, or the one told, shown.
fn renamed(titles: RenamedTitles, answer: Answer, desk: WritingDesk) {
    let RenamedTitles {
        section,
        mine,
        theirs,
        kept,
    } = titles;
    if answer == Answer::KeptMine {
        kept.keep(mine.clone(), theirs);
        desk.structure.retitle(section, mine);
        return;
    }
    kept.take(theirs.clone());
    if let Ok(Some(shown)) = document().query_selector(&format!(
        ".heading-row[data-section=\"{section}\"] .heading"
    )) {
        shown.set_text_content(Some(&theirs));
    }
}

/// The chosen scenes taken out of the book or deleted, and the chosen sections removed, the last first.
fn removed_chosen(
    scenes: Vec<SceneId>,
    sections: Vec<SectionId>,
    answer: Answer,
    desk: WritingDesk,
) {
    desk.choosing.let_go();
    match (answer, desk.side) {
        (Answer::TakenOut, _) => {
            desk.loose.include(scenes.clone());
            for scene in scenes {
                desk.structure.take_out(scene);
            }
        }
        (_, Side::Book) => {
            for scene in scenes {
                desk.structure.delete(scene);
            }
        }
        (_, Side::Loose) => {
            for scene in scenes {
                desk.loose.delete(scene);
            }
        }
    }
    for section in sections.into_iter().rev() {
        desk.structure.remove(section);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_chosen_scenes_tells_what_is_chosen_and_the_ways_out() {
        // expect: scenes alone in the book
        assert_eq!(
            chosen_told(2, 0, Side::Book),
            vec!["chosen-scenes", "chosen-ways-book"]
        );
        // and: scenes alone among the loose ones
        assert_eq!(
            chosen_told(1, 0, Side::Loose),
            vec!["chosen-scenes", "chosen-ways-loose"]
        );
    }

    #[test]
    fn removing_chosen_sections_tells_they_go_whole() {
        // expect: sections alone
        assert_eq!(
            chosen_told(0, 1, Side::Book),
            vec!["chosen-sections", "chosen-whole", "chosen-ways-book"]
        );
        // and: sections with scenes
        assert_eq!(
            chosen_told(3, 2, Side::Book),
            vec!["chosen-both", "chosen-whole", "chosen-ways-book"]
        );
    }
}
