use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::column;
use crate::feedback::column::Allowed;
use crate::feedback::followed;
use crate::feedback::followed::FollowedFeedback;
use crate::feedback::mentioning::Mentionable;
use crate::feedback::model::{About, Feedback, FeedbackId, ReadingCopyPlace};
use crate::feedback::pending::PendingHere;
use crate::feedback::service;
use crate::feedback::service::Asked;
use crate::feedback::thread;
use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::service as readings;
use crate::readings::switcher;
use crate::route;
use crate::scenes::model::SceneId;
use crate::speech;

/// What the inspector looks at, whose feedback it shows: a scene, on it or a passage in it, or a section itself.
#[derive(Clone)]
enum Inspected {
    Scene(SceneId),
    Section(SectionId),
}

impl Inspected {
    /// Whether a piece is on what is inspected, as the feedback asked for it finds it:
    /// on the scene or a passage in it, or on the section itself.
    fn holds(&self, piece: &Feedback) -> bool {
        let About::ReadingCopy { place, .. } = &piece.about;
        match (self, place) {
            (
                Self::Scene(scene),
                ReadingCopyPlace::Scene(on) | ReadingCopyPlace::Passage { scene: on, .. },
            ) => on == scene,
            (Self::Section(section), ReadingCopyPlace::Section(on)) => on == section,
            _ => false,
        }
    }

    /// Which of the project's feedback is asked for: on the scene and the passages in it, or on the section.
    fn asked(&self, project: &ProjectId) -> Asked {
        match self {
            Self::Scene(scene) => Asked {
                scenes: vec![scene.clone()],
                ..Asked::in_project(project)
            },
            Self::Section(section) => Asked {
                sections: vec![section.clone()],
                ..Asked::in_project(project)
            },
        }
    }

    /// What is said where nothing was given on it.
    fn none_yet(&self) -> &'static str {
        match self {
            Self::Scene(_) => "feedback-none-on-scene",
            Self::Section(_) => "feedback-none-on-section",
        }
    }

    /// What is said of a piece on all of it, rather than on a passage.
    fn on_the_whole(&self) -> &'static str {
        match self {
            Self::Scene(_) => "feedback-on-the-scene",
            Self::Section(_) => "feedback-on-the-section",
        }
    }
}

/// The feedback given on a scene, in the scene's inspector.
pub fn on_scene(scene: SceneId, project: String) -> impl IntoView {
    InspectedFeedback::on(Inspected::Scene(scene), project).view()
}

/// The feedback given on a section itself, in the section's inspector.
pub fn on_section(section: SectionId, project: String) -> impl IntoView {
    InspectedFeedback::on(Inspected::Section(section), project).view()
}

/// The feedback given on what is inspected: grouped by the copy it was given in, each copy named with its times,
/// each piece shown as it was given, marked done there by whoever may write, and opened in its copy.
/// Only what is not done yet is counted and shown; what is done is put away, and shown again when asked for.
/// Built once, it asks for what was given and follows what is heard about it.
#[derive(Clone, Copy)]
struct InspectedFeedback {
    inspected: StoredValue<Inspected>,
    /// The project as the address names it.
    project: StoredValue<String>,
    given: RwSignal<Vec<Feedback>>,
    copies: LocalResource<Vec<ListedReadingCopy>>,
    allowed: Allowed,
    showing_done: RwSignal<bool>,
    shown: Memo<Vec<Feedback>>,
    not_done: Memo<usize>,
}

impl InspectedFeedback {
    fn on(inspected: Inspected, project: String) -> Self {
        provide_context(thread::Threads::here());
        let id = route::project_id(&project);
        Mentionable::provided_for(&id, None);
        let given = RwSignal::new(Vec::<Feedback>::new());
        let showing_done = RwSignal::new(false);
        let feedback = Self {
            inspected: StoredValue::new(inspected),
            given,
            copies: LocalResource::new({
                let id = id.clone();

                move || {
                    let project = id.clone();

                    async move { readings::copies(&project).await.unwrap_or_default() }
                }
            }),
            allowed: Allowed::in_project(&project),
            project: StoredValue::new(project),
            showing_done,
            shown: Memo::new(move |_| {
                let showing_done = showing_done.get();
                given.with(|given| crate::feedback::inspected::shown_among(given, showing_done))
            }),
            not_done: Memo::new(move |_| {
                given.with(|given| given.iter().filter(|piece| !piece.done).count())
            }),
        };
        feedback.follow_what_is_heard(&id);

        feedback
    }

    /// Asks for what was given on what is inspected, at first and whenever something was missed,
    /// and takes in what is heard: what went is dropped, and what changed is asked for, kept where it is still on it.
    fn follow_what_is_heard(self, project: &ProjectId) {
        let asked = self
            .inspected
            .with_value(|inspected| inspected.asked(project));
        let (inspected, given) = (self.inspected, self.given);
        let followed = expect_context::<FollowedFeedback>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_none() || heard.missed {
                let asked = asked.clone();
                leptos::task::spawn_local(async move {
                    if let Ok(found) = service::submitted(&asked, None).await {
                        _ = given.try_set(found);
                    }
                });
                return;
            }
            given.update(|given| given.retain(|piece| !heard.is_gone(&piece.id)));
            let changed = heard.changed_on_the_work();
            if changed.is_empty() {
                return;
            }
            leptos::task::spawn_local(async move {
                if let Ok(found) = service::pieces(&changed).await {
                    let on_it = inspected.with_value(|inspected| {
                        found
                            .into_iter()
                            .filter(|piece| inspected.holds(piece))
                            .collect()
                    });
                    _ = given.try_update(|given| followed::taken_in(given, &changed, on_it, true));
                }
            });
        });
    }

    /// How many pieces given are done, which are put away unless asked for.
    fn done(self) -> usize {
        self.given.with(Vec::len) - self.not_done.get()
    }

    fn show_done_or_put_away(self) {
        self.showing_done.update(|showing| *showing = !*showing);
    }

    /// What is said where nothing is shown: that none was given on it, or none is left to do; nothing otherwise.
    fn empty_said(self) -> Option<&'static str> {
        match (
            self.given.with(Vec::is_empty),
            self.shown.with(Vec::is_empty),
        ) {
            (true, _) => Some(self.inspected.with_value(Inspected::none_yet)),
            (false, true) => Some("feedback-none-not-done"),
            (false, false) => None,
        }
    }

    /// A piece marked done or not done takes the place of the one held.
    fn marked(self, marked: Feedback) {
        _ = self.given.try_update(|given| {
            if let Some(held) = given.iter_mut().find(|piece| piece.id == marked.id) {
                *held = marked;
            }
        });
    }

    fn deleted(self, piece: &FeedbackId) {
        _ = self
            .given
            .try_update(|held| held.retain(|held| held.id != *piece));
    }

    fn view(self) -> impl IntoView {
        let shown = self.shown;
        let in_reading_copies = Memo::new(move |_| {
            shown.with(|shown| crate::feedback::inspected::reading_copies_of(shown))
        });

        html::section()
            .class("feedback-on-scene")
            .attr("aria-label", speech::said("feedback"))
            .child((
                html::h3().class("tally").child(move || {
                    speech::say_about("feedback-given", "count", &self.not_done.get().to_string())
                }),
                move || {
                    self.empty_said()
                        .map(|said| html::p().class("empty").child(speech::said(said)))
                },
                For(ForProps::builder()
                    .each(move || in_reading_copies.get())
                    .key(Clone::clone)
                    .children(move |reading_copy| in_reading_copy(self, reading_copy))
                    .build()),
                move || (self.done() > 0).then(|| self.showing_done()),
            ))
    }

    /// What shows what is done, with how many are, and puts it away again.
    fn showing_done(self) -> impl IntoView {
        let showing_done = self.showing_done;

        html::button()
            .r#type("button")
            .class("showing-done")
            .attr("aria-pressed", move || showing_done.get().to_string())
            .on(ev::click, move |_| self.show_done_or_put_away())
            .child(move || match showing_done.get() {
                true => speech::say("feedback-hide-done"),
                false => speech::say_about("feedback-show-done", "count", &self.done().to_string()),
            })
    }
}

/// The pieces shown: all of them while what is done is shown, else those not done.
fn shown_among(given: &[Feedback], showing_done: bool) -> Vec<Feedback> {
    given
        .iter()
        .filter(|piece| showing_done || !piece.done)
        .cloned()
        .collect()
}

/// The copies the pieces were given in, each once, in the order they first come.
fn reading_copies_of(pieces: &[Feedback]) -> Vec<ReadingCopyId> {
    let mut reading_copies: Vec<ReadingCopyId> = Vec::new();
    for piece in pieces {
        let About::ReadingCopy { reading_copy, .. } = &piece.about;
        if !reading_copies.contains(reading_copy) {
            reading_copies.push(reading_copy.clone());
        }
    }

    reading_copies
}

/// The pieces given in one copy.
fn given_in(pieces: &[Feedback], reading_copy: &ReadingCopyId) -> Vec<Feedback> {
    pieces
        .iter()
        .filter(|piece| {
            let About::ReadingCopy {
                reading_copy: given_in,
                ..
            } = &piece.about;
            given_in == reading_copy
        })
        .cloned()
        .collect()
}

/// The feedback given in one copy, under the copy's name and times.
fn in_reading_copy(feedback: InspectedFeedback, reading_copy: ReadingCopyId) -> impl IntoView {
    let reading_copy = StoredValue::new(reading_copy);
    let listed = Memo::new(move |_| {
        feedback.copies.get().and_then(|copies| {
            reading_copy.with_value(|reading_copy| {
                copies
                    .iter()
                    .find(|listed| listed.id == *reading_copy)
                    .cloned()
            })
        })
    });
    let theirs = Memo::new(move |_| {
        feedback.shown.with(|shown| {
            reading_copy.with_value(|reading_copy| {
                crate::feedback::inspected::given_in(shown, reading_copy)
            })
        })
    });

    html::section()
        .class("copy-group")
        .attr("aria-label", move || {
            listed.get().map(|listed| listed.name).unwrap_or_default()
        })
        .child((
            html::div().class("copy-head").child((
                html::b().child(move || listed.get().map(|listed| listed.name)),
                html::span().child(move || listed.get().map(|listed| switcher::copy_line(&listed))),
            )),
            For(ForProps::builder()
                .each(move || theirs.get())
                .key(Clone::clone)
                .children(move |piece| InspectedPiece::of(piece, feedback).view())
                .build()),
        ))
}

/// A piece given on what is inspected, marked done there by whoever may write and deleted by whoever may;
/// marked done while what is done is put away, it fades before it goes, otherwise it stays where it is.
#[derive(Clone, Copy)]
struct InspectedPiece {
    piece: StoredValue<Feedback>,
    feedback: InspectedFeedback,
    marking_done: Action<bool, ()>,
    deleting: Action<(), ()>,
    /// Whether it shows as done: at once when marked, back as it was if marking failed.
    shown_done: RwSignal<bool>,
    /// Whether it is leaving, once marked done while what is done is put away.
    leaving: RwSignal<bool>,
}

impl InspectedPiece {
    fn of(piece: Feedback, feedback: InspectedFeedback) -> Self {
        let done = piece.done;
        let shown_done = RwSignal::new(done);
        let leaving = RwSignal::new(false);
        let counted_again = use_context::<PendingHere>();
        let piece = StoredValue::new(piece);
        let id = move || piece.with_value(|piece| piece.id.clone());

        Self {
            piece,
            feedback,
            marking_done: Action::new_local(move |marked_done: &bool| {
                let (id, marked_done) = (id(), *marked_done);
                shown_done.set(marked_done);

                async move {
                    match service::mark_done(&id, marked_done).await {
                        Ok(marked) => {
                            if let Some(not_done) = counted_again {
                                not_done.again();
                            }
                            if marked_done && !feedback.showing_done.get_untracked() {
                                _ = set_timeout(
                                    move || _ = leaving.try_set(true),
                                    column::SETTLED_BEFORE_LEAVING,
                                );
                            }
                            _ = set_timeout(
                                move || feedback.marked(marked),
                                column::SETTLED_BEFORE_LEAVING + column::LEAVING_FOR,
                            );
                        }
                        Err(_) => shown_done.set(done),
                    }
                }
            }),
            deleting: Action::new_local(move |_: &()| {
                let id = id();

                async move {
                    if service::delete(&id).await.is_ok() {
                        if let Some(not_done) = counted_again {
                            not_done.again();
                        }
                        feedback.deleted(&id);
                    }
                }
            }),
            shown_done,
            leaving,
        }
    }

    fn view(self) -> impl IntoView {
        self.piece.with_value(|piece| {
            html::article()
                .class("note")
                .class(("leaving", move || self.leaving.get()))
                .child((
                    column::who(piece),
                    self.about(),
                    column::said(&piece.comment, piece.erased),
                    self.foot(),
                    thread::thread(
                        piece.id.clone(),
                        piece.replies,
                        thread::ReadByGuests::of(piece, false),
                    ),
                ))
        })
    }

    /// What in the copy it was given on: a quote of its passage, or the scene or section as a whole.
    fn about(self) -> AnyView {
        let on_the_whole = self.feedback.inspected.with_value(Inspected::on_the_whole);

        self.piece.with_value(|piece| {
            let About::ReadingCopy { place, .. } = &piece.about;
            match place {
                ReadingCopyPlace::Passage { quote, .. } => html::p()
                    .class("quote")
                    .attr("title", speech::say_about("feedback-quote", "quote", quote))
                    .child(speech::say_about(
                        "feedback-quote",
                        "quote",
                        &column::shortened(quote),
                    ))
                    .into_any(),
                _ => html::p()
                    .class("on")
                    .child(speech::said(on_the_whole))
                    .into_any(),
            }
        })
    }

    /// Under what it says: where it opens in its copy, what leads to its page, deleting it, and its mark done.
    fn foot(self) -> impl IntoView {
        let allowed = self.feedback.allowed;
        let (yours, done, asked, opened, page) = self.piece.with_value(|piece| {
            let About::ReadingCopy { reading_copy, .. } = &piece.about;
            self.feedback.project.with_value(|project| {
                (
                    piece.by_you,
                    piece.done,
                    column::deleting_asked_of(piece),
                    format!(
                        "{}?feedback={}",
                        route::reading_copy(project, &reading_copy.to_string()),
                        piece.id
                    ),
                    route::feedback_piece(project, &piece.id),
                )
            })
        });

        html::div().class("note-foot").child((
            html::a()
                .class("open-in-copy")
                .href(opened)
                .child(speech::said("feedback-open-in-copy")),
            column::piece_links(page, true),
            move || {
                (yours || allowed.deleting.get()).then(|| {
                    column::deleting_given(&asked, "feedback-delete-comment", self.deleting)
                })
            },
            column::done_mark(done, self.shown_done, self.marking_done, allowed.marking),
        ))
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;
    use crate::feedback::model::FeedbackKind;

    fn on(place: ReadingCopyPlace) -> Feedback {
        Feedback {
            id: FeedbackId::from("piece".to_owned()),
            about: About::ReadingCopy {
                reading_copy: ReadingCopyId::from("copy".to_owned()),
                place,
            },
            kind: FeedbackKind::Comment,
            comment: Vec::new(),
            draft: false,
            by_you: false,
            written_by: None,
            by_a_guest: false,
            written_at: OffsetDateTime::UNIX_EPOCH,
            submitted_at: Some(OffsetDateTime::UNIX_EPOCH),
            edited: false,
            done: false,
            replies: 0,
            erased: false,
        }
    }

    fn scene(id: &str) -> SceneId {
        SceneId::from(id.to_owned())
    }

    fn section(id: &str) -> SectionId {
        SectionId::from(id.to_owned())
    }

    fn passage_in(scene: SceneId) -> ReadingCopyPlace {
        ReadingCopyPlace::Passage {
            scene,
            block_path: vec![0],
            from: 0,
            to: 5,
            quote: "boats".to_owned(),
        }
    }

    fn in_reading_copy(id: &str, reading_copy: &str, done: bool) -> Feedback {
        Feedback {
            id: FeedbackId::from(id.to_owned()),
            about: About::ReadingCopy {
                reading_copy: ReadingCopyId::from(reading_copy.to_owned()),
                place: ReadingCopyPlace::Whole,
            },
            done,
            ..on(ReadingCopyPlace::Whole)
        }
    }

    fn named(pieces: &[Feedback]) -> Vec<String> {
        pieces.iter().map(|piece| piece.id.to_string()).collect()
    }

    #[test]
    fn what_is_done_is_shown_only_when_asked_for() {
        // given: a piece done and one not
        let given = [
            in_reading_copy("done", "first", true),
            in_reading_copy("open", "first", false),
        ];

        // expect: put away, only the one not done is shown
        assert_eq!(named(&shown_among(&given, false)), ["open"]);
        // and: shown, both are
        assert_eq!(named(&shown_among(&given, true)), ["done", "open"]);
    }

    #[test]
    fn pieces_are_grouped_by_their_copies_in_the_order_the_copies_first_come() {
        // given: pieces in two copies, mixed
        let given = [
            in_reading_copy("a", "second", false),
            in_reading_copy("b", "first", false),
            in_reading_copy("c", "second", false),
        ];

        // when: the copies are told, and what was given in one
        let reading_copies = reading_copies_of(&given);
        let in_second = given_in(&given, &ReadingCopyId::from("second".to_owned()));

        // then: each copy comes once, where it first came
        assert_eq!(
            reading_copies
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["second", "first"]
        );
        // and: a copy holds only what was given in it
        assert_eq!(named(&in_second), ["a", "c"]);
    }

    #[test]
    fn a_scene_holds_what_is_on_it_or_on_a_passage_in_it_and_nothing_else() {
        // given: a scene inspected
        let inspected = Inspected::Scene(scene("harbour"));

        // expect: it holds a piece on itself and on a passage in it
        assert!(inspected.holds(&on(ReadingCopyPlace::Scene(scene("harbour")))));
        assert!(inspected.holds(&on(passage_in(scene("harbour")))));
        // and: none on another scene, a passage there, a section or the whole copy
        assert!(!inspected.holds(&on(ReadingCopyPlace::Scene(scene("market")))));
        assert!(!inspected.holds(&on(passage_in(scene("market")))));
        assert!(!inspected.holds(&on(ReadingCopyPlace::Section(section("morning")))));
        assert!(!inspected.holds(&on(ReadingCopyPlace::Whole)));
    }

    #[test]
    fn a_section_holds_only_what_is_on_itself() {
        // given: a section inspected
        let inspected = Inspected::Section(section("morning"));

        // expect: it holds a piece on itself
        assert!(inspected.holds(&on(ReadingCopyPlace::Section(section("morning")))));
        // and: none on another section, on a scene or a passage, or on the whole copy
        assert!(!inspected.holds(&on(ReadingCopyPlace::Section(section("evening")))));
        assert!(!inspected.holds(&on(ReadingCopyPlace::Scene(scene("harbour")))));
        assert!(!inspected.holds(&on(passage_in(scene("harbour")))));
        assert!(!inspected.holds(&on(ReadingCopyPlace::Whole)));
    }
}
