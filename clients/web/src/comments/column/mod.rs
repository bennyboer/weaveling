/// What begins comments in the column: on the whole copy, and a new draft being written.
mod beginning;
/// What begins comments on places in the reading view, and what the column shares with it.
mod commenting;
/// How the column keeps up: it follows what is heard about the copy's comments,
/// points out the piece asked for, and marks the comments in the text.
mod following;
/// The list of what was given in the column, whoever sees it.
mod given_list;
/// Which pieces each list of the column holds, worked out without signals.
mod listed;
#[cfg(test)]
mod listed_tests;
/// One comment in the column, as a note.
mod note;
/// Your drafts in the column, with what submits them all together.
mod your_drafts;

pub(crate) use crate::comments::piece_shown::{done_mark, what_about};
pub use commenting::Commenting;

use std::time::Duration;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::column::commenting::Writing;
use crate::comments::model::{About, Comment, CommentId, ReadingCopyPlace};
use crate::comments::piece_shown::SeenBy;
use crate::comments::seen_by;
use crate::comments::service;
use crate::comments::thread;
use crate::comments::trashing::Trashing;
use crate::comments::under_the_mark;
use crate::comments::under_the_mark::{MarkedPiece, Marks};
use crate::members::roles::Roles;
use crate::readings;
use crate::readings::model::Work;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::components::drawer;
use crate::shared::components::drawer::{Drawer, Edge, Inside};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

pub const COMMENTS: &str = "reading-comments";

/// The reading copy the column is opened on, and what the reading view shares with it:
/// what is being commented, the drawer the column stands in, the work read,
/// what the reader may do, and the project a piece's own page lies in, if any.
pub struct ReadingCopyShown {
    pub reading_copy: ReadingCopyId,
    pub commenting: Commenting,
    pub drawer: Drawer,
    pub work: RwSignal<Option<Work>>,
    pub allowed: Allowed,
    pub project: Option<String>,
}

/// The comments on a reading copy as the column holds it: what is being written in it, what last failed,
/// and the drafts and the comments given it shows, each in its own list.
/// Built once, it asks for the copy's comments and follows it live, marks it in the text,
/// and points out a piece asked for; the views only read it and ask it to act.
#[derive(Clone, Copy)]
pub struct CommentsColumn {
    reading_copy: StoredValue<ReadingCopyId>,
    comments: RwSignal<Vec<Comment>>,
    writing: RwSignal<Option<Writing>>,
    failed: Refused,
    work: RwSignal<Option<Work>>,
    drawer: Drawer,
    allowed: Allowed,
    pub(super) writing_for_the_readers: Signal<bool>,
    /// The project a piece's own page lies in; none where the column leads into no project.
    project: StoredValue<Option<String>>,
    /// How a member's comment goes into the project's trash; none for a guest, whose comment is deleted for good.
    trashing: StoredValue<Option<Trashing>>,
    /// A piece asked to be shown in the column, as from its mark in the text: the list holding it shows it.
    asked: RwSignal<Option<CommentId>>,
    drafts: Memo<Vec<Comment>>,
    given: Memo<Vec<Comment>>,
    /// Who the comments shown are narrowed to, as the column's picker chose; anyone while nobody is.
    seen_by: RwSignal<Option<SeenBy>>,
    /// The comments given that are seen by whoever is chosen.
    shown: Memo<Vec<Comment>>,
    submitting: Action<(), ()>,
}

impl CommentsColumn {
    pub fn on_reading_copy(shown: ReadingCopyShown) -> Self {
        let ReadingCopyShown {
            reading_copy,
            commenting,
            drawer,
            work,
            allowed,
            project,
        } = shown;
        let trashing = project
            .as_deref()
            .filter(|_| allowed.seeing_others)
            .map(Trashing::in_project);
        provide_context(thread::Threads::here(trashing.clone()));
        let comments = commenting.comments;
        let failed = Refused::new();
        let drafts = Memo::new(move |_| comments.with(|comments| listed::drafts_among(comments)));
        let given = Memo::new(move |_| comments.with(|comments| listed::given(comments)));
        let seen_by = RwSignal::new(None);
        let submitting = Action::new_local(move |_: &()| {
            let shown: Vec<CommentId> = drafts.with_untracked(|drafts| listed::ids_of(drafts));

            async move {
                match service::submit(&shown).await {
                    Ok(submitted) => comments.update(|comments| {
                        for sent in submitted {
                            listed::replaced_in(comments, sent);
                        }
                    }),
                    Err(failure) => failed.tell(failure),
                }
            }
        });
        let column = Self {
            reading_copy: StoredValue::new(reading_copy),
            comments,
            writing: commenting.writing,
            failed,
            work,
            drawer,
            allowed,
            writing_for_the_readers: commenting.writing_for_the_readers,
            trashing: StoredValue::new(trashing),
            project: StoredValue::new(project),
            asked: RwSignal::new(None),
            drafts,
            given,
            seen_by,
            shown: Memo::new(move |_| {
                given.with(|given| listed::seen_by_among(given, seen_by.get()))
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
    fn drafts(self) -> Memo<Vec<Comment>> {
        self.drafts
    }

    /// The comments everyone submitted, done or not, seen by whoever is chosen.
    fn shown(self) -> Memo<Vec<Comment>> {
        self.shown
    }

    /// Whether nothing is said about the copy yet, and nothing is being written.
    fn nothing_said(self) -> bool {
        self.drafts.with(Vec::is_empty)
            && self.given.with(Vec::is_empty)
            && self.writing.with(Option::is_none)
    }

    /// Submits all your drafts together, so everyone in the project sees them.
    fn submit(self) {
        self.submitting.dispatch(());
    }

    fn submitting(self) -> bool {
        self.submitting.pending().get()
    }

    /// Begins a comment on the whole copy.
    fn begin_on_the_whole(self) {
        let whole = About::ReadingCopy {
            reading_copy: self.reading_copy.get_value(),
            place: ReadingCopyPlace::Whole,
        };
        self.writing.set(Some(Writing::New(whole)));
    }

    /// Opens a piece of yours to be changed, which closes whatever else was being written.
    fn change(self, piece: CommentId) {
        self.writing.set(Some(Writing::Changed(piece)));
    }

    fn being_changed(self, piece: &CommentId) -> bool {
        self.writing
            .with(|writing| writing.as_ref() == Some(&Writing::Changed(piece.clone())))
    }

    /// Stops writing, what was written left unsaved.
    fn stop_writing(self) {
        self.writing.set(None);
    }

    /// A draft saved: it joins the others, and writing stops.
    fn drafted(self, piece: Comment) {
        self.failed.clear();
        self.comments.update(|comments| comments.push(piece));
        self.writing.set(None);
    }

    /// A piece of yours changed: it takes the old one's place, and writing stops.
    fn rewritten(self, piece: Comment) {
        self.failed.clear();
        self.replaced(piece);
        self.writing.set(None);
    }

    /// A piece as the server now holds it takes the place of the one held.
    fn replaced(self, piece: Comment) {
        self.comments
            .update(|comments| listed::replaced_in(comments, piece));
    }

    fn deleted(self, piece: &CommentId) {
        self.comments
            .update(|comments| comments.retain(|held| held.id != *piece));
    }

    /// Whether a comment given and deleted here goes into the project's trash, rather than being gone for good.
    pub(super) fn trashes(self) -> bool {
        self.trashing.with_value(Option::is_some)
    }

    /// A comment of the column went into the trash: it leaves, and a toast tells it, whose Undo brings it back.
    fn trashed(self, piece: Comment) {
        self.deleted(&piece.id);
        self.trashing.with_value(|trashing| {
            if let Some(trashing) = trashing {
                let id = piece.id.clone();
                trashing.tell("comments-trashed", &id, move || {
                    self.brought_back(piece.clone())
                });
            }
        });
    }

    /// A comment taken out of the trash again shows where it was.
    fn brought_back(self, piece: Comment) {
        self.comments.update(|comments| {
            if !comments.iter().any(|held| held.id == piece.id) {
                comments.push(piece);
            }
        });
    }

    /// What was asked failed; it shows above the lists until writing begins anew.
    fn refused(self, failure: ApiError) {
        self.failed.tell(failure);
    }

    /// Shows a comment in the column: it opens, the list holding it shows it, and the piece is
    /// pointed out once drawn, as the column may first open, unfold or turn to what is done.
    fn show(self, piece: &CommentId) {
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
    /// The column in a drawer on the right, and the card a mark in the text shows its comments on.
    /// While nothing is said about the copy, it says so, or shows what it is given for that instead.
    pub fn view(self, nothing_said: Option<ViewFn>) -> impl IntoView {
        (
            self.card_on_the_marks(),
            drawer::drawer(
                self.drawer,
                Edge::Right,
                || speech::say("comments"),
                Inside {
                    id: COMMENTS,
                    named: speech::said("comments").into(),
                    called: "comments",
                    head: (
                        html::p().class("tally").child(speech::said("comments")),
                        move || {
                            (self.allowed.seeing_others && !self.given.with(Vec::is_empty))
                                .then(|| seen_by::picker(self.seen_by))
                        },
                    ),
                    body: self.body(nothing_said),
                },
            ),
        )
    }

    /// What the column holds: what begins comments or a draft begun, what failed, and the lists.
    fn body(self, nothing_said: Option<ViewFn>) -> impl IntoView {
        let any_drafts = Memo::new(move |_| !self.drafts.with(Vec::is_empty));
        let any_given = Memo::new(move |_| !self.given.with(Vec::is_empty));

        (
            move || match self.writing.get() {
                Some(Writing::New(about)) => {
                    untrack(|| beginning::a_new_draft(about, self)).into_any()
                }
                _ => beginning::on_the_whole(self).into_any(),
            },
            self.failed.shown(),
            move || {
                self.nothing_said()
                    .then(|| crate::comments::column::nothing_yet(nothing_said.as_ref()))
            },
            move || any_drafts.get().then(|| your_drafts::your_drafts(self)),
            move || {
                any_given
                    .get()
                    .then(|| given_list::given_comments(self.shown(), self))
            },
        )
    }

    /// The card on the comments marked in the text, leading to each in the column.
    fn card_on_the_marks(self) -> impl IntoView {
        let marked = move || {
            let pieces: Vec<Comment> = self.shown.get_untracked();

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
            text: ".reading-view .work",
            marked,
            resting: CARD_AFTER,
            actions: move |piece: Comment| {
                html::button()
                    .r#type("button")
                    .class("open-in-column")
                    .on(ev::click, move |_| self.show(&piece.id))
                    .child(speech::said("mark-card-open"))
                    .into_any()
            },
            tapped: move |piece: Comment| self.show(&piece.id),
        })
    }
}

/// What shows while nothing is said about the copy: what the column is given for that, or a line saying so.
pub(super) fn nothing_yet(nothing_said: Option<&ViewFn>) -> AnyView {
    match nothing_said {
        Some(shown) => shown.run(),
        None => html::p()
            .class("nothing-yet")
            .child(speech::said("comments-nothing-yet"))
            .into_any(),
    }
}

/// What you may do with the comments others gave in a project:
/// mark it done, as its authors and owners may, and delete it, as only its owners may.
#[derive(Clone, Copy)]
pub struct Allowed {
    pub marking: Signal<bool>,
    pub deleting: Signal<bool>,
    /// Whether the column holds others' comments too, so it is offered by whoever gave it.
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

    /// What a guest may do: give comments of their own and follow the replies to it, and nothing that leads into the project;
    /// as they see no one else's, there is nobody to read it by.
    pub fn as_a_guest() -> Self {
        Self {
            marking: Signal::stored(false),
            deleting: Signal::stored(false),
            seeing_others: false,
        }
    }
}

/// How long the pointer rests on a mark in a copy before the card with its comments show.
const CARD_AFTER: Duration = Duration::from_millis(400);
