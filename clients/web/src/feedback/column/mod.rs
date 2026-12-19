/// What begins feedback in the column: on the whole copy, and a new draft being written.
mod beginning;
/// What begins comments and remarks on places in the reading view, and what the column shares with it.
mod commenting;
/// How the column keeps up: it follows what is heard about the copy's feedback,
/// points out the piece asked for, and marks the feedback in the text.
mod following;
/// The lists of what was given in the column: the comments and the remarks.
mod given_list;
/// Which pieces each list of the column holds, worked out without signals.
mod listed;
#[cfg(test)]
mod listed_tests;
/// One piece of feedback in the column, as a note.
mod note;
/// Your drafts in the column, with what submits them all together.
mod your_drafts;

pub(crate) use crate::feedback::piece_shown::{done_mark, what_about};
pub use commenting::Commenting;

use std::time::Duration;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::drawer;
use crate::drawer::{Drawer, Edge, Inside};
use crate::feedback::column::commenting::Writing;
use crate::feedback::model::{About, Feedback, FeedbackId, FeedbackKind, ReadingCopyPlace};
use crate::feedback::service;
use crate::feedback::thread;
use crate::feedback::under_the_mark;
use crate::feedback::under_the_mark::{MarkedPiece, Marks};
use crate::http::ApiError;
use crate::members::roles::Roles;
use crate::problem::Refused;
use crate::readings;
use crate::readings::model::Book;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

pub const FEEDBACK: &str = "reading-feedback";

/// The reading copy the column is opened on, and what the reading view shares with it:
/// what is being commented, the drawer the column stands in, the book read,
/// what the reader may do, and the project a piece's own page lies in, if any.
pub struct ReadingCopyShown {
    pub reading_copy: ReadingCopyId,
    pub commenting: Commenting,
    pub drawer: Drawer,
    pub book: RwSignal<Option<Book>>,
    pub allowed: Allowed,
    pub project: Option<String>,
}

/// The feedback on a reading copy as the column holds it: what is being written in it, what last failed,
/// and the drafts, comments and remarks it shows, each in its own list.
/// Built once, it asks for the copy's feedback and follows it live, marks it in the text,
/// and points out a piece asked for; the views only read it and ask it to act.
#[derive(Clone, Copy)]
pub struct FeedbackColumn {
    reading_copy: StoredValue<ReadingCopyId>,
    feedback: RwSignal<Vec<Feedback>>,
    writing: RwSignal<Option<Writing>>,
    failed: Refused,
    book: RwSignal<Option<Book>>,
    drawer: Drawer,
    allowed: Allowed,
    remarking: Signal<bool>,
    /// The project a piece's own page lies in; none where the column leads into no project.
    project: StoredValue<Option<String>>,
    /// A piece asked to be shown in the column, as from its mark in the text: the list holding it shows it.
    asked: RwSignal<Option<FeedbackId>>,
    drafts: Memo<Vec<Feedback>>,
    comments: Memo<Vec<Feedback>>,
    remarks: Memo<Vec<Feedback>>,
    submitting: Action<(), ()>,
}

impl FeedbackColumn {
    pub fn on_reading_copy(shown: ReadingCopyShown) -> Self {
        let ReadingCopyShown {
            reading_copy,
            commenting,
            drawer,
            book,
            allowed,
            project,
        } = shown;
        provide_context(thread::Threads::here());
        let feedback = commenting.feedback;
        let failed = Refused::new();
        let drafts = Memo::new(move |_| feedback.with(|feedback| listed::drafts_among(feedback)));
        let submitting = Action::new_local(move |_: &()| {
            let shown: Vec<FeedbackId> = drafts.with_untracked(|drafts| listed::ids_of(drafts));

            async move {
                match service::submit(&shown).await {
                    Ok(submitted) => feedback.update(|feedback| {
                        for sent in submitted {
                            listed::replaced_in(feedback, sent);
                        }
                    }),
                    Err(failure) => failed.tell(failure),
                }
            }
        });
        let column = Self {
            reading_copy: StoredValue::new(reading_copy),
            feedback,
            writing: commenting.writing,
            failed,
            book,
            drawer,
            allowed,
            remarking: commenting.remarking,
            project: StoredValue::new(project),
            asked: RwSignal::new(None),
            drafts,
            comments: Memo::new(move |_| {
                feedback.with(|feedback| listed::given_among(feedback, FeedbackKind::Comment))
            }),
            remarks: Memo::new(move |_| {
                feedback.with(|feedback| listed::given_among(feedback, FeedbackKind::Remark))
            }),
            submitting,
        };
        column.forget_what_failed_once_writing();
        column.follow_what_is_heard();
        column.point_at_the_piece_opened_at();
        column.point_at_what_is_asked();
        column.mark_in_the_text();

        column
    }

    /// Your drafts, which only you see until you submit them.
    fn drafts(self) -> Memo<Vec<Feedback>> {
        self.drafts
    }

    /// The comments everyone submitted, done or not.
    fn comments(self) -> Memo<Vec<Feedback>> {
        self.comments
    }

    /// The remarks the authors left, done or not.
    fn remarks(self) -> Memo<Vec<Feedback>> {
        self.remarks
    }

    /// Whether nothing is said about the copy yet, and nothing is being written.
    fn nothing_said(self) -> bool {
        self.drafts.with(Vec::is_empty)
            && self.comments.with(Vec::is_empty)
            && self.remarks.with(Vec::is_empty)
            && self.writing.with(Option::is_none)
    }

    /// Submits all your drafts together, so everyone in the project sees them.
    fn submit(self) {
        self.submitting.dispatch(());
    }

    fn submitting(self) -> bool {
        self.submitting.pending().get()
    }

    /// Begins a comment or a remark on the whole copy.
    fn begin_on_the_whole(self, kind: FeedbackKind) {
        let whole = About::ReadingCopy {
            reading_copy: self.reading_copy.get_value(),
            place: ReadingCopyPlace::Whole,
        };
        self.writing.set(Some(Writing::New(whole, kind)));
    }

    /// Opens a piece of yours to be changed, which closes whatever else was being written.
    fn change(self, piece: FeedbackId) {
        self.writing.set(Some(Writing::Changed(piece)));
    }

    fn being_changed(self, piece: &FeedbackId) -> bool {
        self.writing
            .with(|writing| writing.as_ref() == Some(&Writing::Changed(piece.clone())))
    }

    /// Stops writing, what was written left unsaved.
    fn stop_writing(self) {
        self.writing.set(None);
    }

    /// A draft saved: it joins the others, and writing stops.
    fn drafted(self, piece: Feedback) {
        self.failed.clear();
        self.feedback.update(|feedback| feedback.push(piece));
        self.writing.set(None);
    }

    /// A piece of yours changed: it takes the old one's place, and writing stops.
    fn rewritten(self, piece: Feedback) {
        self.failed.clear();
        self.replaced(piece);
        self.writing.set(None);
    }

    /// A piece as the server now holds it takes the place of the one held.
    fn replaced(self, piece: Feedback) {
        self.feedback
            .update(|feedback| listed::replaced_in(feedback, piece));
    }

    fn deleted(self, piece: &FeedbackId) {
        self.feedback
            .update(|feedback| feedback.retain(|held| held.id != *piece));
    }

    /// What was asked failed; it shows above the lists until writing begins anew.
    fn refused(self, failure: ApiError) {
        self.failed.tell(failure);
    }

    /// Shows a piece of feedback in the column: it opens, the list holding it shows it, and the piece is
    /// pointed out once drawn, as the column may first open, unfold or turn to what is done.
    fn show(self, piece: &FeedbackId) {
        self.drawer.open();
        self.asked.set(Some(piece.clone()));
    }

    fn forget_what_failed_once_writing(self) {
        Effect::new(move |_| {
            if self.writing.with(Option::is_some) {
                self.failed.clear();
            }
        });
    }
    /// The column in a drawer on the right, and the card a mark in the text shows its feedback on.
    /// While nothing is said about the copy, it says so, or shows what it is given for that instead.
    pub fn view(self, nothing_said: Option<ViewFn>) -> impl IntoView {
        (
            self.card_on_the_marks(),
            drawer::drawer(
                self.drawer,
                Edge::Right,
                || speech::say("feedback"),
                Inside {
                    id: FEEDBACK,
                    named: speech::said("feedback").into(),
                    called: "feedback",
                    head: html::p().class("tally").child(speech::said("feedback")),
                    body: self.body(nothing_said),
                },
            ),
        )
    }

    /// What the column holds: what begins feedback or a draft begun, what failed, and the lists.
    fn body(self, nothing_said: Option<ViewFn>) -> impl IntoView {
        let any_drafts = Memo::new(move |_| !self.drafts.with(Vec::is_empty));
        let any_comments = Memo::new(move |_| !self.comments.with(Vec::is_empty));
        let any_remarks = Memo::new(move |_| !self.remarks.with(Vec::is_empty));

        (
            move || match self.writing.get() {
                Some(Writing::New(about, kind)) => {
                    untrack(|| beginning::a_new_draft(about, kind, self)).into_any()
                }
                _ => beginning::on_the_whole(self).into_any(),
            },
            self.failed.shown(),
            move || {
                self.nothing_said()
                    .then(|| crate::feedback::column::nothing_yet(nothing_said.as_ref()))
            },
            move || any_drafts.get().then(|| your_drafts::your_drafts(self)),
            move || {
                any_remarks
                    .get()
                    .then(|| given_list::remarks_given(self.remarks(), self))
            },
            move || {
                any_comments
                    .get()
                    .then(|| given_list::given_feedback(self.comments(), self))
            },
        )
    }

    /// The card on the comments and remarks marked in the text, leading to each in the column.
    fn card_on_the_marks(self) -> impl IntoView {
        let marked = move || {
            let pieces: Vec<Feedback> = self.comments.with_untracked(|comments| {
                self.remarks
                    .with_untracked(|remarks| comments.iter().chain(remarks).cloned().collect())
            });

            pieces
                .into_iter()
                .filter_map(|piece| {
                    let About::ReadingCopy { place, .. } = &piece.about;
                    let words = readings::pointing::words_of(place)?;

                    Some(MarkedPiece { piece, words })
                })
                .collect()
        };

        under_the_mark::card_on_the_marks(Marks {
            text: ".reading-view .book",
            marked,
            resting: CARD_AFTER,
            actions: move |piece: Feedback| {
                html::button()
                    .r#type("button")
                    .class("open-in-column")
                    .on(ev::click, move |_| self.show(&piece.id))
                    .child(speech::said("mark-card-open"))
                    .into_any()
            },
            tapped: move |piece: Feedback| self.show(&piece.id),
        })
    }
}

/// What shows while nothing is said about the copy: what the column is given for that, or a line saying so.
pub(super) fn nothing_yet(nothing_said: Option<&ViewFn>) -> AnyView {
    match nothing_said {
        Some(shown) => shown.run(),
        None => html::p()
            .class("nothing-yet")
            .child(speech::said("feedback-nothing-yet"))
            .into_any(),
    }
}

/// What you may do with the feedback others gave in a project:
/// mark it done, as its authors and owners may, and delete it, as only its owners may.
#[derive(Clone, Copy)]
pub struct Allowed {
    pub marking: Signal<bool>,
    pub deleting: Signal<bool>,
    /// Whether the column holds others' feedback too, so it is offered by whoever gave it.
    pub seeing_others: bool,
}

impl Allowed {
    pub fn in_project(project: &str) -> Self {
        let roles = expect_context::<Roles>();
        let project = StoredValue::new(project.to_owned());

        Self {
            marking: Signal::derive(move || project.with_value(|project| roles.may_write(project))),
            deleting: Signal::derive(move || project.with_value(|project| roles.owns(project))),
            seeing_others: true,
        }
    }

    /// What a guest may do: give feedback of their own and follow the replies to it, and nothing that leads into the project;
    /// as they see no one else's, there is nobody to read it by.
    pub fn as_a_guest() -> Self {
        Self {
            marking: Signal::stored(false),
            deleting: Signal::stored(false),
            seeing_others: false,
        }
    }
}

/// How long the pointer rests on a mark in a copy before the card with its feedback shows.
const CARD_AFTER: Duration = Duration::from_millis(400);

/// A message told with a count, so the language may choose its plural.
pub(super) fn counted(message: &str, count: usize) -> String {
    let mut args = FluentArgs::new();
    args.set("count", count);

    speech::say_with_args(message, &args)
}
