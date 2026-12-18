use std::collections::HashMap;
use std::time::Duration;

use feedback_contract::SubjectDTO;
use fluent_bundle::FluentArgs;
use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::hooks;
use time::OffsetDateTime;

use crate::dialog;
use crate::drawer;
use crate::drawer::{Drawer, Edge, Inside};
use crate::feedback::composer;
use crate::feedback::followed;
use crate::feedback::followed::FollowedFeedback;
use crate::feedback::model::{
    About, CommentBlock, CommentRun, Feedback, FeedbackId, FeedbackKind, ReadingCopyPlace, Who,
};
use crate::feedback::service;
use crate::feedback::service::Asked;
use crate::feedback::thread;
use crate::feedback::under_the_mark;
use crate::feedback::under_the_mark::{MarkedPiece, Marks};
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
use crate::members::roles::Roles;
use crate::moment;
use crate::outline::model::SectionId;
use crate::problem::Refused;
use crate::readings;
use crate::readings::model::Book;
use crate::readings::reading_copies::ReadingCopyId;
use crate::readings::view::safe_link;
use crate::route;
use crate::scenes::model::SceneId;
use crate::speech;

pub const FEEDBACK: &str = "reading-feedback";

/// What is being written in the column, if anything: a new draft of a comment or a remark about something,
/// or one of your drafts changed.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Writing {
    New(About, FeedbackKind),
    Changed(FeedbackId),
}

/// Begins comments on places in the reading view, from wherever a place is offered.
/// In a reading copy it opens the feedback and starts a draft there about the place.
/// On the live work, which keeps changing, it asks first to make a copy the comment or the remark goes into.
/// Whoever may leave remarks, a project's owners and authors, is offered to begin a remark beside a comment.
#[derive(Clone, Copy)]
pub struct Commenting {
    copy: StoredValue<Option<(ReadingCopyId, Drawer)>>,
    feedback: RwSignal<Vec<Feedback>>,
    writing: RwSignal<Option<Writing>>,
    on_the_live_work: RwSignal<Option<(ReadingCopyPlace, FeedbackKind)>>,
    remarking: Signal<bool>,
    choosing_on: RwSignal<Option<ReadingCopyPlace>>,
}

impl Commenting {
    pub fn in_copy(copy: ReadingCopyId, drawer: Drawer, remarking: Signal<bool>) -> Self {
        Self {
            copy: StoredValue::new(Some((copy, drawer))),
            ..Self::on_the_live_work(remarking)
        }
    }

    pub fn on_the_live_work(remarking: Signal<bool>) -> Self {
        Self {
            copy: StoredValue::new(None),
            feedback: RwSignal::new(Vec::new()),
            writing: RwSignal::new(None),
            on_the_live_work: RwSignal::new(None),
            remarking,
            choosing_on: RwSignal::new(None),
        }
    }

    /// Whether the menu to choose a comment or a remark stands open beside this place.
    pub fn choosing_on(self, place: &ReadingCopyPlace) -> bool {
        self.choosing_on.with(|open| open.as_ref() == Some(place))
    }

    /// Opens the menu to choose a comment or a remark beside a place, so any other one closes.
    pub fn choose_on(self, place: ReadingCopyPlace) {
        self.choosing_on.set(Some(place));
    }

    /// Whether you may leave remarks here, as an owner or an author of the project.
    pub fn may_remark(self) -> bool {
        self.remarking.get()
    }

    /// The place a comment or a remark on the live work was begun about, and which of them,
    /// while it waits for a copy to be made for it.
    pub fn begun_on_the_live_work(self) -> RwSignal<Option<(ReadingCopyPlace, FeedbackKind)>> {
        self.on_the_live_work
    }

    /// Where you have a draft of that kind about the place already, that draft is opened to be changed
    /// and pointed at in the column instead, so one place gathers what you say about it.
    pub fn begin(self, place: ReadingCopyPlace, kind: FeedbackKind) {
        let Some((copy, drawer)) = self.copy.get_value() else {
            self.on_the_live_work.set(Some((place, kind)));
            return;
        };
        drawer.open();
        match self.draft_on(&place, kind) {
            Some(draft) => {
                self.writing.set(Some(Writing::Changed(draft.clone())));
                _ = request_animation_frame(move || pointed_at_in_the_column(&draft));
            }
            None => self.writing.set(Some(Writing::New(
                About::ReadingCopy {
                    reading_copy: copy,
                    place,
                },
                kind,
            ))),
        }
    }

    /// Whether you have a draft of that kind about this very place, so what offers to begin one can say so.
    pub fn drafted_on(self, place: &ReadingCopyPlace, kind: FeedbackKind) -> bool {
        self.draft_on(place, kind).is_some()
    }

    /// How many comments given are not done yet, in the whole copy; remarks are the authors' own and not counted.
    pub fn not_done(self) -> usize {
        self.feedback
            .with(|feedback| feedback.iter().filter(|piece| left_to_do(piece)).count())
    }

    /// How many comments not done yet lie in each section of the book: on the section itself, or on a scene of it or a passage in one.
    pub fn not_done_by_section(self, book: &Book) -> HashMap<SectionId, usize> {
        let section_of: HashMap<&SceneId, &SectionId> = book
            .sections
            .iter()
            .flat_map(|outlined| {
                outlined
                    .scenes
                    .iter()
                    .map(move |scene| (scene, &outlined.section))
            })
            .collect();
        let mut counted = HashMap::new();
        self.feedback.with(|feedback| {
            for piece in feedback.iter().filter(|piece| left_to_do(piece)) {
                let About::ReadingCopy { place, .. } = &piece.about;
                let section = match place {
                    ReadingCopyPlace::Section(section) => Some(section),
                    ReadingCopyPlace::Scene(scene) | ReadingCopyPlace::Passage { scene, .. } => {
                        section_of.get(scene).copied()
                    }
                    ReadingCopyPlace::Whole => None,
                };
                if let Some(section) = section {
                    *counted.entry(section.clone()).or_insert(0) += 1;
                }
            }
        });

        counted
    }

    /// Your first draft of that kind about this very place, if any.
    fn draft_on(self, place: &ReadingCopyPlace, kind: FeedbackKind) -> Option<FeedbackId> {
        self.feedback.with(|feedback| {
            feedback
                .iter()
                .find(|piece| {
                    let About::ReadingCopy { place: about, .. } = &piece.about;

                    piece.draft && piece.by_you && piece.kind == kind && about == place
                })
                .map(|piece| piece.id.clone())
        })
    }
}

/// Whether a piece is a comment given and not done yet, which is what is counted as left to do.
fn left_to_do(piece: &Feedback) -> bool {
    !piece.draft && !piece.done && piece.kind == FeedbackKind::Comment
}

/// Brings a piece of feedback in the column into sight and makes it pulse a moment, as places in the text do.
fn pointed_at_in_the_column(feedback: &FeedbackId) {
    if let Ok(Some(found)) =
        document().query_selector(&format!("#{FEEDBACK} [data-feedback=\"{feedback}\"]"))
    {
        readings::pointing::pulse(found);
    }
}

/// The feedback on a reading copy as the column holds it: what is being written in it, what last failed,
/// and the drafts, comments and remarks it shows, each in its own list.
/// Built once, it asks for the copy's feedback and follows it live, marks it in the text,
/// and points out a piece asked for; the views only read it and ask it to act.
#[derive(Clone, Copy)]
pub struct FeedbackColumn {
    copy: StoredValue<ReadingCopyId>,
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
    pub fn on_reading_copy(
        copy: ReadingCopyId,
        commenting: Commenting,
        drawer: Drawer,
        book: RwSignal<Option<Book>>,
        allowed: Allowed,
        project: Option<String>,
    ) -> Self {
        provide_context(thread::Threads::here());
        let feedback = commenting.feedback;
        let failed = Refused::new();
        let drafts = Memo::new(move |_| feedback.with(|feedback| drafts_among(feedback)));
        let submitting = Action::new_local(move |_: &()| {
            let shown: Vec<FeedbackId> = drafts.with_untracked(|drafts| ids_of(drafts));

            async move {
                match service::submit(&shown).await {
                    Ok(submitted) => feedback.update(|feedback| {
                        for sent in submitted {
                            replaced_in(feedback, sent);
                        }
                    }),
                    Err(failure) => failed.tell(failure),
                }
            }
        });
        let column = Self {
            copy: StoredValue::new(copy),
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
                feedback.with(|feedback| given_among(feedback, FeedbackKind::Comment))
            }),
            remarks: Memo::new(move |_| {
                feedback.with(|feedback| given_among(feedback, FeedbackKind::Remark))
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
            reading_copy: self.copy.get_value(),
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
            .update(|feedback| replaced_in(feedback, piece));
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

    /// Takes in what is heard about the copy's feedback: what went is dropped, what changed is asked for,
    /// and all of it is asked anew at first and whenever something was missed.
    fn follow_what_is_heard(self) {
        let subject = SubjectDTO::ReadingCopy(self.copy.get_value().to_string()).to_string();
        let followed = expect_context::<FollowedFeedback>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_none() || heard.missed {
                self.ask_anew();
                return;
            }
            let any_gone = self
                .feedback
                .with_untracked(|feedback| feedback.iter().any(|piece| heard.is_gone(&piece.id)));
            if any_gone {
                self.feedback
                    .update(|feedback| feedback.retain(|piece| !heard.is_gone(&piece.id)));
            }
            let changed = heard.changed_on(&subject);
            if changed.is_empty() {
                return;
            }
            leptos::task::spawn_local(async move {
                if let Ok(found) = service::pieces(&changed).await {
                    _ = self.feedback.try_update(|feedback| {
                        followed::taken_in(feedback, &changed, found, true);
                    });
                }
            });
        });
    }

    /// Asks for the copy's feedback anew: everyone's submitted, then your drafts.
    fn ask_anew(self) {
        let asked = Asked::in_copy(&self.copy.get_value());
        leptos::task::spawn_local(async move {
            let found = match service::submitted(&asked, None).await {
                Ok(mut found) => service::drafts(&asked).await.map(|drafts| {
                    found.extend(drafts);
                    found
                }),
                Err(failure) => Err(failure),
            };
            match found {
                Ok(found) => _ = self.feedback.try_set(found),
                Err(failure) => self.failed.tell(failure),
            }
        });
    }

    /// Where the copy was opened at a piece of its feedback (`?feedback=`), as from the writing view or a mail,
    /// brings that piece's place into sight once the feedback and the text are there, and makes it pulse;
    /// a reply opens the column at its thread, pointed out there, its piece's place only brought into sight,
    /// so pointing at it does not end the reply's pulse.
    fn point_at_the_piece_opened_at(self) {
        let Some(asked) =
            untrack(|| hooks::use_query_map().read().get("feedback")).map(FeedbackId::from)
        else {
            return;
        };
        let threads = expect_context::<thread::Threads>();
        let root = RwSignal::new(None::<(FeedbackId, bool)>);
        leptos::task::spawn_local(async move {
            if let Ok(Some((piece, reply))) = service::on_its_page(&asked).await {
                let to_a_reply = reply.is_some();
                if let Some(reply) = reply {
                    threads.opened_at(piece.id.clone(), piece.replies, reply);
                    self.drawer.open();
                }
                _ = root.try_set(Some((piece.id, to_a_reply)));
            }
        });
        Effect::new(move |pointed: Option<bool>| {
            if pointed == Some(true) {
                return true;
            }
            let Some((asked, to_a_reply)) = root.get() else {
                return false;
            };
            let place = self.feedback.with(|feedback| {
                feedback
                    .iter()
                    .find(|piece| piece.id == asked)
                    .map(|piece| piece.about.clone())
            });
            let Some(About::ReadingCopy { place, .. }) = place else {
                return false;
            };
            if self.book.with(Option::is_none) {
                return false;
            }
            _ = request_animation_frame(move || {
                _ = request_animation_frame(move || {
                    if to_a_reply {
                        readings::pointing::bring_into_sight(&place);
                    } else {
                        readings::pointing::point_at(&place);
                    }
                });
            });

            true
        });
    }

    /// Points out each piece asked to be shown in the column, once it is drawn there.
    fn point_at_what_is_asked(self) {
        Effect::new(move |_| {
            if let Some(piece) = self.asked.get() {
                crate::feedback::column::pointed_at_once_drawn(piece, DRAWN_WITHIN);
            }
        });
    }

    /// Paints the passages of the drafts, the comments not done and done, and the remarks in the text.
    fn mark_in_the_text(self) {
        let comments = self.comments;
        let not_done = Memo::new(move |_| comments.with(|given| done_among(given, false)));
        let done = Memo::new(move |_| comments.with(|given| done_among(given, true)));
        crate::feedback::column::marked_in_the_text(DRAFTS_IN_THE_TEXT, self.drafts, self.book);
        crate::feedback::column::marked_in_the_text(GIVEN_IN_THE_TEXT, not_done, self.book);
        crate::feedback::column::marked_in_the_text(DONE_IN_THE_TEXT, done, self.book);
        crate::feedback::column::marked_in_the_text(REMARKS_IN_THE_TEXT, self.remarks, self.book);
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
                    untrack(|| a_new_draft(about, kind, self)).into_any()
                }
                _ => on_the_whole(self).into_any(),
            },
            self.failed.shown(),
            move || {
                self.nothing_said()
                    .then(|| crate::feedback::column::nothing_yet(nothing_said.as_ref()))
            },
            move || any_drafts.get().then(|| your_drafts(self)),
            move || {
                any_remarks
                    .get()
                    .then(|| remarks_given(self.remarks(), self))
            },
            move || {
                any_comments
                    .get()
                    .then(|| given_feedback(self.comments(), self))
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

/// Your drafts among the feedback held.
fn drafts_among(feedback: &[Feedback]) -> Vec<Feedback> {
    feedback
        .iter()
        .filter(|piece| piece.draft && piece.by_you)
        .cloned()
        .collect()
}

/// The pieces of a kind submitted among the feedback held, done or not.
fn given_among(feedback: &[Feedback], kind: FeedbackKind) -> Vec<Feedback> {
    feedback
        .iter()
        .filter(|piece| !piece.draft && piece.kind == kind)
        .cloned()
        .collect()
}

/// The pieces done, or those not done, among some.
fn done_among(pieces: &[Feedback], done: bool) -> Vec<Feedback> {
    pieces
        .iter()
        .filter(|piece| piece.done == done)
        .cloned()
        .collect()
}

fn ids_of(pieces: &[Feedback]) -> Vec<FeedbackId> {
    pieces.iter().map(|piece| piece.id.clone()).collect()
}

/// A piece as the server now holds it takes the place of the one held by its id; one not held is left out.
fn replaced_in(feedback: &mut [Feedback], piece: Feedback) {
    if let Some(held) = feedback.iter_mut().find(|held| held.id == piece.id) {
        *held = piece;
    }
}

/// What shows while nothing is said about the copy: what the column is given for that, or a line saying so.
fn nothing_yet(nothing_said: Option<&ViewFn>) -> AnyView {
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

/// How many frames a piece asked to be shown may take to be drawn in the column, about a second.
const DRAWN_WITHIN: u32 = 60;

fn pointed_at_once_drawn(piece: FeedbackId, frames_left: u32) {
    _ = request_animation_frame(move || {
        let drawn = document()
            .query_selector(&format!("#{FEEDBACK} [data-feedback=\"{piece}\"]"))
            .ok()
            .flatten();
        match drawn {
            Some(found) => readings::pointing::pulse(found),
            None if frames_left > 0 => {
                crate::feedback::column::pointed_at_once_drawn(piece, frames_left - 1)
            }
            None => {}
        }
    });
}

/// What begins feedback on the whole copy: a comment, and beside it a remark for whoever may leave one.
fn on_the_whole(column: FeedbackColumn) -> impl IntoView {
    move || match column.remarking.get() {
        false => html::button()
            .r#type("button")
            .class("comment-on")
            .on(ev::click, move |_| {
                column.begin_on_the_whole(FeedbackKind::Comment)
            })
            .child((
                icons::mark(Icon::Comment),
                html::span().child(speech::said("feedback-comment-on-whole")),
            ))
            .into_any(),
        true => html::div()
            .class("on-the-whole")
            .child((
                html::span()
                    .class("hint")
                    .child(speech::said("feedback-on-whole")),
                html::div().class("both").child((
                    beginning_on_the_whole(column, FeedbackKind::Comment),
                    beginning_on_the_whole(column, FeedbackKind::Remark),
                )),
            ))
            .into_any(),
    }
}

/// What begins a comment or a remark on the whole copy, beside the other.
fn beginning_on_the_whole(column: FeedbackColumn, kind: FeedbackKind) -> impl IntoView {
    let (class, named, icon, said) = match kind {
        FeedbackKind::Comment => (
            "comment-on",
            "feedback-comment-on-whole",
            Icon::Comment,
            "feedback-comment-on-passage",
        ),
        FeedbackKind::Remark => (
            "comment-on remark",
            "feedback-remark-on-whole",
            Icon::Remark,
            "feedback-remark-on-passage",
        ),
    };

    html::button()
        .r#type("button")
        .class(class)
        .attr("aria-label", speech::said(named))
        .on(ev::click, move |_| column.begin_on_the_whole(kind))
        .child((icons::mark(icon), html::span().child(speech::said(said))))
}

/// The mark of a remark, beside who left it or on a draft of one.
pub(crate) fn remark_mark() -> impl IntoView {
    html::span()
        .class("remark-mark")
        .child(speech::said("feedback-remark"))
}

/// What the button that submits your drafts says: how many comments, how many remarks, or both.
fn submitted_said(drafts: &[Feedback]) -> String {
    let remarks = drafts
        .iter()
        .filter(|draft| draft.kind == FeedbackKind::Remark)
        .count();
    let comments = drafts.len() - remarks;

    match (comments, remarks) {
        (_, 0) => counted("feedback-submit", comments),
        (0, _) => counted("feedback-submit-remarks", remarks),
        _ => {
            let mut args = FluentArgs::new();
            args.set("comments", comments);
            args.set("remarks", remarks);

            speech::say_with("feedback-submit-both", &args)
        }
    }
}

fn any_remark(drafts: &[Feedback]) -> bool {
    drafts
        .iter()
        .any(|draft| draft.kind == FeedbackKind::Remark)
}

/// Your drafts in a dashed box, with the button that submits them all together.
fn your_drafts(column: FeedbackColumn) -> impl IntoView {
    let drafts = column.drafts();
    let asking = RwSignal::new(false);

    html::section()
        .class("drafts")
        .attr("aria-label", speech::said("feedback-your-drafts-named"))
        .child((
            html::div().class("drafts-head").child((
                html::b().child(move || {
                    speech::say_about(
                        "feedback-your-drafts",
                        "count",
                        &drafts.with(Vec::len).to_string(),
                    )
                }),
                html::span()
                    .class("hint")
                    .child(speech::said("feedback-drafts-only-you")),
            )),
            notes(drafts, column),
            html::button()
                .r#type("button")
                .class("submit")
                .disabled(move || column.submitting())
                .on(ev::click, move |_| asking.set(true))
                .child(move || drafts.with(|drafts| submitted_said(drafts))),
            html::p().class("hint").child(move || {
                speech::say(match drafts.with(|drafts| any_remark(drafts)) {
                    true => "feedback-submit-hint-remarks",
                    false => "feedback-submit-hint",
                })
            }),
            move || {
                asking.get().then(|| {
                    view! { <Portal>{submitting_asked(column, asking)}</Portal> }
                })
            },
        ))
}

/// Asks before your drafts are submitted, as once submitted everyone in the project sees them.
fn submitting_asked(column: FeedbackColumn, asking: RwSignal<bool>) -> impl IntoView {
    let drafts = column.drafts();
    let close = move || asking.set(false);

    dialog::modal(
        Signal::derive(speech::said("feedback-submit-asked")),
        "submit-feedback",
        close,
        (
            move || {
                let comments = drafts.with(|drafts| {
                    drafts
                        .iter()
                        .filter(|piece| piece.kind == FeedbackKind::Comment)
                        .count()
                });

                (comments > 0).then(|| html::p().child(counted("feedback-submit-fate", comments)))
            },
            move || {
                drafts
                    .with(|drafts| any_remark(drafts))
                    .then(|| html::p().child(speech::said("feedback-submit-fate-remarks")))
            },
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("feedback-submit-cancel")),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .on(ev::click, move |_| {
                        close();
                        column.submit();
                    })
                    .child(move || drafts.with(|drafts| submitted_said(drafts))),
            )),
        ),
    )
}

/// A message told with a count, so the language may choose its plural.
fn counted(message: &str, count: usize) -> String {
    let mut args = FluentArgs::new();
    args.set("count", count);

    speech::say_with(message, &args)
}

/// How the feedback everyone submitted is shown: what is left to do, what is done, or each reader's together.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Showing {
    NotDone,
    Done,
    ByReader,
}

/// A list of what was given in the column, the comments or the remarks: folded open or away,
/// and shown as chosen, what is not done, what is done, or each reader's together.
/// Built once, it unfolds and turns to a piece asked to be shown in the column, where it holds that piece.
#[derive(Clone, Copy)]
struct GivenList {
    pieces: Memo<Vec<Feedback>>,
    column: FeedbackColumn,
    showing: RwSignal<Showing>,
    open: RwSignal<bool>,
    done: Memo<usize>,
}

impl GivenList {
    fn of(pieces: Memo<Vec<Feedback>>, column: FeedbackColumn) -> Self {
        let list = Self {
            pieces,
            column,
            showing: RwSignal::new(Showing::NotDone),
            open: RwSignal::new(true),
            done: Memo::new(move |_| {
                pieces.with(|pieces| pieces.iter().filter(|piece| piece.done).count())
            }),
        };
        list.show_what_is_asked();

        list
    }

    /// Where a piece asked to be shown lies in this list, the list unfolds and shows what it is among: done or not done.
    fn show_what_is_asked(self) {
        Effect::new(move |_| {
            let Some(asked) = self.column.asked.get() else {
                return;
            };
            let done = self.pieces.with_untracked(|pieces| {
                pieces
                    .iter()
                    .find(|piece| piece.id == asked)
                    .map(|piece| piece.done)
            });
            if let Some(done) = done {
                let wanted = if done {
                    Showing::Done
                } else {
                    Showing::NotDone
                };
                if self.showing.get_untracked() != wanted {
                    self.showing.set(wanted);
                }
                if !self.open.get_untracked() {
                    self.open.set(true);
                }
            }
        });
    }

    fn count(self) -> String {
        self.pieces.with(Vec::len).to_string()
    }

    /// The pieces given, as chosen: the choice of what is shown, and what it shows;
    /// each reader's together only where it is offered.
    fn shown_as_chosen(self, offered_by_reader: bool) -> impl IntoView {
        (
            html::div()
                .class("showing")
                .child(crate::button_group::button_group(
                    speech::said("feedback-showing"),
                    self.choices(offered_by_reader),
                )),
            move || match self.showing.get() {
                Showing::ByReader => self.by_reader().into_any(),
                kept => self.done_or_not(kept == Showing::Done).into_any(),
            },
        )
    }

    /// The choices of what is shown, those not done and those done with how many there are, and each reader's.
    fn choices(self, offered_by_reader: bool) -> impl IntoView {
        let (pieces, showing, done) = (self.pieces, self.showing, self.done);
        let choice = move |shown: Showing, said: Signal<String>| {
            crate::button_group::group_button(
                Signal::derive(move || showing.get() == shown),
                move || showing.set(shown),
                said,
                None,
            )
        };

        (
            choice(
                Showing::NotDone,
                Signal::derive(move || {
                    counted("feedback-not-done", pieces.with(Vec::len) - done.get())
                }),
            ),
            choice(
                Showing::Done,
                Signal::derive(move || counted("feedback-done", done.get())),
            ),
            offered_by_reader.then(|| {
                choice(
                    Showing::ByReader,
                    Signal::derive(|| speech::say("feedback-by-reader")),
                )
            }),
        )
    }

    /// The pieces done, or those not done, saying so where there are none.
    fn done_or_not(self, wanted: bool) -> impl IntoView {
        let pieces = self.pieces;
        let shown = Memo::new(move |_| pieces.with(|pieces| done_among(pieces, wanted)));

        (
            move || {
                shown.with(Vec::is_empty).then(|| {
                    html::p()
                        .class("nothing-yet")
                        .child(speech::said(if wanted {
                            "feedback-none-done"
                        } else {
                            "feedback-none-not-done"
                        }))
                })
            },
            notes(shown, self.column),
        )
    }

    /// Each reader's feedback together, under their name, in the order they first gave any.
    fn by_reader(self) -> impl IntoView {
        let pieces = self.pieces;
        let readers = Memo::new(move |_| {
            pieces.with(|pieces| crate::feedback::column::in_order_of_first(pieces, writer_of))
        });

        For(ForProps::builder()
            .each(move || readers.get())
            .key(Clone::clone)
            .children(move |reader| self.of_reader(reader))
            .build())
    }

    fn of_reader(self, reader: String) -> impl IntoView {
        let pieces = self.pieces;
        let named = StoredValue::new(reader.clone());
        let theirs = Memo::new(move |_| {
            pieces.with(|pieces| {
                named.with_value(|named| {
                    crate::feedback::column::written_by(pieces, named, writer_of)
                })
            })
        });

        html::section()
            .class("reader")
            .attr("aria-label", reader.clone())
            .child((html::h3().child(reader), notes(theirs, self.column)))
    }
}

/// The feedback everyone submitted, under its count, shown as chosen.
fn given_feedback(given: Memo<Vec<Feedback>>, column: FeedbackColumn) -> impl IntoView {
    let list = GivenList::of(given, column);

    html::section()
        .class("given")
        .attr("aria-label", speech::said("feedback-given-named"))
        .child((
            folding(
                move || speech::say_about("feedback-given", "count", &list.count()),
                list.open,
            ),
            move || {
                list.open
                    .get()
                    .then(|| list.shown_as_chosen(column.allowed.seeing_others))
            },
        ))
}

/// A heading that folds away what stands under it, open at first, its count beside its name.
fn folding(
    named: impl Fn() -> String + Send + Sync + 'static,
    open: RwSignal<bool>,
) -> impl IntoView {
    html::h2().class("folding").child(
        html::button()
            .r#type("button")
            .attr("aria-expanded", move || open.get().to_string())
            .on(ev::click, move |_| open.update(|open| *open = !*open))
            .child((icons::mark(Icon::Chevron), html::span().child(named))),
    )
}

/// The remarks the authors left on the copy, above the feedback, for every reader of it.
/// Whoever may mark them done chooses between those not done and those done, as with the feedback;
/// a guest finds them all together as what the authors say, nothing of them marked.
fn remarks_given(remarks: Memo<Vec<Feedback>>, column: FeedbackColumn) -> impl IntoView {
    let list = GivenList::of(remarks, column);
    let (named, title) = match column.allowed.seeing_others {
        true => ("feedback-remarks-named", "feedback-remarks"),
        false => (
            "feedback-from-the-authors-named",
            "feedback-from-the-authors",
        ),
    };

    html::section()
        .class("given remarks")
        .attr("aria-label", speech::said(named))
        .child((
            folding(
                move || speech::say_about(title, "count", &list.count()),
                list.open,
            ),
            move || {
                list.open.get().then(|| match column.allowed.marking.get() {
                    true => list.shown_as_chosen(false).into_any(),
                    false => notes(remarks, column).into_any(),
                })
            },
        ))
}

fn notes(shown: Memo<Vec<Feedback>>, column: FeedbackColumn) -> impl IntoView {
    For(ForProps::builder()
        .each(move || shown.get())
        .key(|piece| piece.clone())
        .children(move |piece| Note::of(piece, column).view())
        .build())
}

/// Who wrote a piece of feedback, as the column names them: you, their name, or a member where it is not known.
/// Whoever wrote a piece, as feedback names them; a piece erased names nobody, saying it was deleted.
fn writer_of(piece: &Feedback) -> String {
    match piece.erased {
        true => speech::say("feedback-erased-writer"),
        false => named(piece.by_you, piece.written_by.as_ref()),
    }
}

/// Whoever wrote something, as feedback names them: you, their name, or a former member where it is not known any more.
pub(crate) fn named(by_you: bool, written_by: Option<&String>) -> String {
    match (written_by, by_you) {
        (_, true) => speech::say("feedback-you"),
        (Some(name), false) => name.clone(),
        (None, false) => speech::say("feedback-by-a-former-member"),
    }
}

/// Whoever wrote the pieces, as `writer` names them, each once, in the order they first gave any.
fn in_order_of_first(pieces: &[Feedback], writer: impl Fn(&Feedback) -> String) -> Vec<String> {
    let mut writers: Vec<String> = Vec::new();
    for piece in pieces {
        let named = writer(piece);
        if !writers.contains(&named) {
            writers.push(named);
        }
    }

    writers
}

/// The pieces one writer wrote, as `writer` names them.
fn written_by(
    pieces: &[Feedback],
    named: &str,
    writer: impl Fn(&Feedback) -> String,
) -> Vec<Feedback> {
    pieces
        .iter()
        .filter(|piece| writer(piece) == named)
        .cloned()
        .collect()
}

/// The names the passages of feedback are painted under in the text, as `::highlight(name)` styles them:
/// your drafts, the feedback given and not done yet, and what is done.
const DRAFTS_IN_THE_TEXT: &str = "feedback-draft";
const GIVEN_IN_THE_TEXT: &str = "feedback-given";
const DONE_IN_THE_TEXT: &str = "feedback-done";
const REMARKS_IN_THE_TEXT: &str = "feedback-remark";

/// Marks the passages of some feedback in the copy's text under a name, whenever that feedback or the text change,
/// and no more once the copy is left.
/// They are painted, not wrapped, so nothing of the text as it is drawn is touched.
fn marked_in_the_text(
    name: &'static str,
    pieces: Memo<Vec<Feedback>>,
    book: RwSignal<Option<Book>>,
) {
    Effect::new(move |_| {
        let places: Vec<ReadingCopyPlace> = pieces.with(|pieces| {
            pieces
                .iter()
                .map(|draft| {
                    let About::ReadingCopy { place, .. } = &draft.about;
                    place.clone()
                })
                .collect()
        });
        book.track();
        _ = request_animation_frame(move || {
            let words: Vec<_> = places
                .iter()
                .filter_map(readings::pointing::words_of)
                .collect();
            if words.is_empty() {
                readings::pointing::unhighlighted(name);
            } else {
                readings::pointing::highlighted(name, &words);
            }
        });
    });
    on_cleanup(move || readings::pointing::unhighlighted(name));
}

/// A draft being started, about what it says above the field; a remark says who will read it.
fn a_new_draft(about: About, kind: FeedbackKind, column: FeedbackColumn) -> impl IntoView {
    let shown_about = about_shown(&about, column);
    let about = StoredValue::new(about);
    let drafting = Action::new_local(move |comment: &Vec<CommentBlock>| {
        let (about, comment) = (about.get_value(), comment.clone());

        async move {
            match service::draft(&about, kind, &comment).await {
                Ok(drafted) => column.drafted(drafted),
                Err(failure) => column.refused(failure),
            }
        }
    });
    let remark = kind == FeedbackKind::Remark;

    html::section()
        .class("note draft writing")
        .class(("remark", remark))
        .attr(
            "aria-label",
            speech::said(match remark {
                true => "feedback-new-remark",
                false => "feedback-new-draft",
            }),
        )
        .child((
            remark.then(remark_mark),
            shown_about,
            remark.then(|| {
                html::p()
                    .class("hint")
                    .child(speech::said("feedback-remark-for-every-reader"))
            }),
            composer::composer(
                Vec::new(),
                kind,
                "feedback-save-draft",
                drafting.pending().into(),
                move |comment| _ = drafting.dispatch(comment),
                move || column.stop_writing(),
                (),
            ),
        ))
}

/// A piece of feedback in the column: a draft of yours, or feedback submitted, with who gave it and when;
/// your own may be changed and deleted, and what is given may be marked done.
#[derive(Clone, Copy)]
struct Note {
    piece: StoredValue<Feedback>,
    column: FeedbackColumn,
    deleting: Action<(), ()>,
    rewriting: Action<Vec<CommentBlock>, ()>,
    marking_done: Action<bool, ()>,
    /// Whether it shows as done: at once when marked, back as it was if marking failed.
    shown_done: RwSignal<bool>,
    /// Whether it is leaving its list, once marked done or not done, before it moves to the other.
    leaving: RwSignal<bool>,
}

impl Note {
    fn of(piece: Feedback, column: FeedbackColumn) -> Self {
        let done = piece.done;
        let shown_done = RwSignal::new(done);
        let leaving = RwSignal::new(false);
        let piece = StoredValue::new(piece);
        let id = move || piece.with_value(|piece| piece.id.clone());

        Self {
            piece,
            column,
            deleting: Action::new_local(move |_: &()| {
                let id = id();

                async move {
                    match service::delete(&id).await {
                        Ok(()) => column.deleted(&id),
                        Err(failure) => column.refused(failure),
                    }
                }
            }),
            rewriting: Action::new_local(move |comment: &Vec<CommentBlock>| {
                let (id, comment) = (id(), comment.clone());

                async move {
                    match service::rewrite(&id, &comment).await {
                        Ok(rewritten) => column.rewritten(rewritten),
                        Err(failure) => column.refused(failure),
                    }
                }
            }),
            marking_done: Action::new_local(move |marked_done: &bool| {
                let (id, marked_done) = (id(), *marked_done);
                shown_done.set(marked_done);

                async move {
                    match service::mark_done(&id, marked_done).await {
                        Ok(marked) => {
                            _ = set_timeout(
                                move || _ = leaving.try_set(true),
                                SETTLED_BEFORE_LEAVING,
                            );
                            _ = set_timeout(
                                move || column.replaced(marked),
                                SETTLED_BEFORE_LEAVING + LEAVING_FOR,
                            );
                        }
                        Err(failure) => {
                            shown_done.set(done);
                            column.refused(failure);
                        }
                    }
                }
            }),
            shown_done,
            leaving,
        }
    }

    fn id(self) -> FeedbackId {
        self.piece.with_value(|piece| piece.id.clone())
    }

    /// Whether it was submitted, rather than a draft.
    fn given(self) -> bool {
        self.piece.with_value(|piece| !piece.draft)
    }

    fn remark(self) -> bool {
        self.piece
            .with_value(|piece| piece.kind == FeedbackKind::Remark)
    }

    fn yours(self) -> bool {
        self.piece.with_value(|piece| piece.by_you)
    }

    fn view(self) -> impl IntoView {
        let being_changed = Memo::new(move |_| self.column.being_changed(&self.id()));
        let (draft, remark) = (!self.given(), self.remark());

        self.piece.with_value(|piece| {
            html::article()
                .class("note")
                .class(("draft", draft))
                .class(("remark", remark))
                .class(("leaving", move || self.leaving.get()))
                .attr("data-feedback", piece.id.to_string())
                .child((
                    (!draft).then(|| who(piece)),
                    (remark && draft).then(remark_mark),
                    about_shown(&piece.about, self.column),
                    move || match being_changed.get() {
                        true => self.rewritten().into_any(),
                        false => self.shown().into_any(),
                    },
                    (!draft).then(|| self.thread()),
                ))
        })
    }

    /// Its comment open to be changed, in place of what it says.
    fn rewritten(self) -> impl IntoView {
        let (held, kind) = self
            .piece
            .with_value(|piece| (piece.comment.clone(), piece.kind));

        composer::composer(
            held,
            kind,
            "feedback-save-draft",
            self.rewriting.pending().into(),
            move |comment| _ = self.rewriting.dispatch(comment),
            move || self.column.stop_writing(),
            (),
        )
    }

    /// What it says, and under it what may be done with it.
    fn shown(self) -> impl IntoView {
        let said = self
            .piece
            .with_value(|piece| crate::feedback::column::said(&piece.comment, piece.erased));

        (
            said,
            html::div().class("note-foot").child((
                self.yours().then(|| self.your_actions()),
                (self.given() && !self.yours()).then_some(move || {
                    self.column.allowed.deleting.get().then(|| {
                        html::div()
                            .class("note-actions")
                            .child(self.deleting_given())
                    })
                }),
                self.links(),
                self.done_mark(),
            )),
        )
    }

    /// Changing and deleting a piece of yours; a draft goes at once, what was given only once asked.
    fn your_actions(self) -> impl IntoView {
        let (change, delete) = match self.given() {
            false => ("feedback-change-draft", "feedback-delete-draft"),
            true => ("feedback-change-comment", "feedback-delete-comment"),
        };

        html::div().class("note-actions").child((
            html::button()
                .r#type("button")
                .attr("aria-label", speech::said(change))
                .on(ev::click, move |_| self.column.change(self.id()))
                .child(speech::said("feedback-change")),
            match self.given() {
                true => self.deleting_given().into_any(),
                false => html::button()
                    .r#type("button")
                    .attr("aria-label", speech::said(delete))
                    .disabled(move || self.deleting.pending().get())
                    .on(ev::click, move |_| _ = self.deleting.dispatch(()))
                    .child(speech::said("feedback-delete"))
                    .into_any(),
            },
        ))
    }

    fn deleting_given(self) -> impl IntoView {
        let asked = self.piece.with_value(deleting_asked_of);

        deleting_given(&asked, "feedback-delete-comment", self.deleting)
    }

    /// What leads to its own page, where it was given in a project.
    fn links(self) -> Option<impl IntoView> {
        let project = self.column.project.get_value()?;

        self.given()
            .then(|| piece_links(route::feedback_piece(&project, &self.id()), true))
    }

    /// Its mark done, on what was given; a guest finds none on the remarks.
    fn done_mark(self) -> Option<impl IntoView> {
        let allowed = self.column.allowed;
        let done = self.piece.with_value(|piece| piece.done);

        (self.given() && (!self.remark() || allowed.seeing_others))
            .then(|| done_mark(done, self.shown_done, self.marking_done, allowed.marking))
    }

    /// The replies to what was given.
    fn thread(self) -> impl IntoView {
        let read_by_guests = self.piece.with_value(|piece| {
            thread::ReadByGuests::of(piece, !self.column.allowed.seeing_others)
        });
        let replies = self.piece.with_value(|piece| piece.replies);

        thread::thread(self.id(), replies, read_by_guests)
    }
}

/// How long a link copied says so, its icon a check.
const COPIED_FOR: Duration = Duration::from_secs(2);

/// What leads to a piece's own page: an icon opening it, where it is not open already,
/// and one copying its address to share it, a check for a moment once copied.
pub(crate) fn piece_links(page: String, opening: bool) -> impl IntoView + use<> {
    let copied = RwSignal::new(None::<bool>);
    let address = format!("{}{page}", window().location().origin().unwrap_or_default());

    html::span().class("piece-links").child((
        opening.then(|| {
            html::a()
                .class("piece-link")
                .href(page)
                .attr("aria-label", speech::said("feedback-open-page"))
                .attr("title", speech::said("feedback-open-page"))
                .child(icons::mark(Icon::OpenPage))
        }),
        html::button()
            .r#type("button")
            .class("piece-link")
            .class(("copied", move || copied.get() == Some(true)))
            .attr("aria-label", speech::said("feedback-copy-link"))
            .attr("title", speech::said("feedback-copy-link"))
            .on(ev::click, move |_| {
                let address = address.clone();
                leptos::task::spawn_local(async move {
                    let written = window().navigator().clipboard().write_text(&address);
                    copied.set(Some(
                        wasm_bindgen_futures::JsFuture::from(written).await.is_ok(),
                    ));
                    _ = set_timeout(move || _ = copied.try_set(None), COPIED_FOR);
                });
            })
            .child((
                move || match copied.get() {
                    Some(true) => icons::mark(Icon::Copied).into_any(),
                    _ => icons::mark(Icon::Link).into_any(),
                },
                html::span()
                    .class("visually-hidden")
                    .attr("aria-live", "polite")
                    .child(move || match copied.get() {
                        Some(true) => speech::say("copy-done"),
                        Some(false) => speech::say("copy-refused"),
                        None => String::new(),
                    }),
            )),
    ))
}

/// What is asked before a piece of feedback given is deleted: whether yours goes for good,
/// or, as an owner deletes someone else's, whether theirs does, naming them.
pub(crate) fn deleting_asked_of(piece: &Feedback) -> String {
    match (piece.by_you, piece.erased) {
        (true, _) => speech::say("feedback-delete-yours-asked"),
        (false, true) => speech::say("feedback-delete-erased-asked"),
        (false, false) => {
            speech::say_about("feedback-delete-theirs-asked", "who", &writer_of(piece))
        }
    }
}

/// The way to delete feedback given, by whoever wrote it or by an owner of the project: a small trash can.
/// It asks first, as once deleted it is gone for everyone.
pub(crate) fn deleting_given(
    asked: &str,
    labelled: &'static str,
    deleting: Action<(), ()>,
) -> impl IntoView + use<> {
    let asked = StoredValue::new(asked.to_owned());
    let asking = RwSignal::new(false);

    (
        html::button()
            .r#type("button")
            .class("delete-given")
            .attr("aria-label", speech::said(labelled))
            .attr("title", speech::said(labelled))
            .disabled(move || deleting.pending().get())
            .on(ev::click, move |_| asking.set(true))
            .child(icons::mark(Icon::Trash)),
        move || {
            asking.get().then(|| {
                view! { <Portal>{deleting_asked(asked.get_value(), deleting, asking)}</Portal> }
            })
        },
    )
}

/// Asks before feedback given is deleted.
fn deleting_asked(
    asked: String,
    deleting: Action<(), ()>,
    asking: RwSignal<bool>,
) -> impl IntoView {
    let close = move || asking.set(false);

    dialog::modal(
        Signal::derive(move || asked.clone()),
        "delete-feedback",
        close,
        (
            html::p().child(speech::said("feedback-delete-theirs-fate")),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("feedback-delete-keep")),
                html::button()
                    .r#type("button")
                    .class("danger")
                    .on(ev::click, move |_| {
                        close();
                        deleting.dispatch(());
                    })
                    .child(speech::said("feedback-delete-for-good")),
            )),
        ),
    )
}

/// How long a piece marked done or not done stays where it is, so its check is seen drawn in, before it fades out,
/// and how long it takes to fade before it moves to where it is shown now.
pub(crate) const SETTLED_BEFORE_LEAVING: Duration = Duration::from_millis(650);
pub(crate) const LEAVING_FOR: Duration = Duration::from_millis(250);

/// Whether a piece of feedback given is done: a circle that marks it so, and back, for whoever may mark it,
/// and a quiet check for anyone else once it is.
/// Marked done just now, its check is drawn in and grows a little before it settles.
pub(crate) fn done_mark(
    done: bool,
    shown_done: RwSignal<bool>,
    marking_done: Action<bool, ()>,
    marking: Signal<bool>,
) -> impl IntoView {
    move || match marking.get() {
        true => html::button()
            .r#type("button")
            .class("done-toggle")
            .class(("drawing", move || shown_done.get() && !done))
            .attr("aria-pressed", move || shown_done.get().to_string())
            .attr("aria-label", speech::said("feedback-mark-done"))
            .attr(
                "title",
                speech::said(if done {
                    "feedback-mark-not-done-title"
                } else {
                    "feedback-mark-done-title"
                }),
            )
            .attr("aria-busy", move || (shown_done.get() != done).to_string())
            .on(ev::click, move |_| {
                if shown_done.get_untracked() == done {
                    marking_done.dispatch(!done);
                }
            })
            .child(check())
            .into_any(),
        false => done
            .then(|| {
                html::span().class("done-mark").child((
                    check(),
                    html::span().child(speech::said("feedback-marked-done")),
                ))
            })
            .into_any(),
    }
}

/// A check in a circle, its stroke drawn in by the stylesheet.
fn check() -> impl IntoView {
    view! {
        <svg class="check" viewBox="0 0 24 24" aria-hidden="true">
            <circle cx="12" cy="12" r="9" />
            <path d="m8 12.5 3 3 5-6" />
        </svg>
    }
}

/// Who gave a piece of feedback and when it was submitted, and whether it was edited since.
pub(crate) fn who(piece: &Feedback) -> impl IntoView + use<> {
    who_wrote(
        (!piece.erased).then(|| writer_of(piece)),
        marked(piece),
        piece.submitted_at.unwrap_or(piece.written_at),
        piece.edited,
        None,
    )
}

/// Who gave a piece of feedback and when, the time leading to the piece's own page, so it can be linked to.
pub(crate) fn who_leading_to(piece: &Feedback, page: String) -> impl IntoView + use<> {
    who_wrote(
        (!piece.erased).then(|| writer_of(piece)),
        marked(piece),
        piece.submitted_at.unwrap_or(piece.written_at),
        piece.edited,
        Some(page),
    )
}

/// How a writer is marked beside their name: as a guest, unless it is you, and a remark as one.
#[derive(Clone, Copy, Default)]
pub(crate) struct Marked {
    pub a_guest: bool,
    pub a_remark: bool,
}

fn marked(piece: &Feedback) -> Marked {
    Marked {
        a_guest: piece.by_a_guest && !piece.by_you,
        a_remark: piece.kind == FeedbackKind::Remark,
    }
}

/// Who wrote something, marked where they are a guest or it is a remark, and when, and whether it was edited since;
/// the time leads to a page of its own where there is one.
/// Something erased has no writer left: it says it was deleted, its initial left empty.
pub(crate) fn who_wrote(
    writer: Option<String>,
    marked: Marked,
    at: OffsetDateTime,
    edited: bool,
    page: Option<String>,
) -> impl IntoView + use<> {
    let erased = writer.is_none();
    let initial = writer
        .as_deref()
        .and_then(|writer| writer.chars().next())
        .map(String::from)
        .unwrap_or_default();
    let writer = writer.unwrap_or_else(|| speech::say("feedback-erased-writer"));
    let when = match page {
        Some(page) => html::a()
            .class("on-its-page")
            .href(page)
            .attr("title", speech::said("feedback-on-its-page"))
            .child(moment::human_time(at))
            .into_any(),
        None => moment::human_time(at).into_any(),
    };

    html::div().class("who").class(("erased", erased)).child((
        html::span()
            .class("initial")
            .attr("aria-hidden", "true")
            .child(initial),
        html::b().child(writer),
        marked.a_guest.then(|| {
            html::span()
                .class("guest-mark")
                .child(speech::said("feedback-guest"))
        }),
        marked.a_remark.then(remark_mark),
        html::small().child((
            when,
            edited.then(|| (" \u{b7} ", speech::said("feedback-edited"))),
        )),
    ))
}

/// What a piece of feedback is about, as a link to that place in the copy.
/// Where the feedback lies over the text, it is put away so the place can be seen.
fn about_shown(about: &About, column: FeedbackColumn) -> impl IntoView + use<> {
    let About::ReadingCopy { place, .. } = about;
    let pointed = place.clone();

    html::button()
        .r#type("button")
        .class("about")
        .attr("title", speech::said("feedback-show-in-the-text"))
        .on(ev::click, move |_| {
            if readings::view::lying_over_the_text() {
                column.drawer.close();
            }
            readings::pointing::point_at(&pointed);
        })
        .child(what_about(place, column.book))
}

pub(crate) fn what_about(place: &ReadingCopyPlace, book: RwSignal<Option<Book>>) -> AnyView {
    match place {
        ReadingCopyPlace::Passage { quote, .. } => {
            let whole = quote.clone();
            let shortened = shortened(quote);

            html::span()
                .class("quote")
                .attr("title", move || {
                    speech::say_about("feedback-quote", "quote", &whole)
                })
                .child(move || speech::say_about("feedback-quote", "quote", &shortened))
                .into_any()
        }
        ReadingCopyPlace::Section(section) => {
            let section = section.clone();
            let title = move || {
                book.with(|held| {
                    held.iter()
                        .flat_map(|held| &held.sections)
                        .find(|outlined| outlined.section == section)
                        .map(|outlined| outlined.title.clone())
                })
                .unwrap_or_default()
            };

            html::span()
                .class("on")
                .child(move || speech::say_about("feedback-on-section", "section", &title()))
                .into_any()
        }
        ReadingCopyPlace::Scene(scene) => {
            let scene = scene.clone();
            let title = move || {
                book.with(|held| {
                    held.iter()
                        .flat_map(|held| &held.sections)
                        .find(|outlined| outlined.scenes.contains(&scene))
                        .map(|outlined| outlined.title.clone())
                })
                .unwrap_or_default()
            };

            html::span()
                .class("on")
                .child(move || speech::say_about("feedback-on-scene", "section", &title()))
                .into_any()
        }
        ReadingCopyPlace::Whole => html::span()
            .class("on")
            .child(speech::said("feedback-on-whole"))
            .into_any(),
    }
}

/// How long a quoted passage may be before it is shortened to its beginning and its end.
const QUOTED_WHOLE_UP_TO: usize = 160;
const QUOTED_FROM_ITS_START: usize = 100;
const QUOTED_FROM_ITS_END: usize = 40;

/// A passage as its feedback quotes it: whole if it is short, else its beginning and its end with an ellipsis between,
/// each cut at a word, so it still says where it begins and where it ends.
pub(crate) fn shortened(quote: &str) -> String {
    let chars: Vec<char> = quote.chars().collect();
    if chars.len() <= QUOTED_WHOLE_UP_TO {
        return quote.to_owned();
    }
    let start: String = chars[..QUOTED_FROM_ITS_START].iter().collect();
    let end: String = chars[chars.len() - QUOTED_FROM_ITS_END..].iter().collect();
    let start = start
        .rsplit_once(char::is_whitespace)
        .map_or(start.as_str(), |(words, _)| words)
        .trim_end();
    let end = end
        .split_once(char::is_whitespace)
        .map_or(end.as_str(), |(_, words)| words)
        .trim_start();

    format!("{start} \u{2026} {end}")
}

/// Someone mentioned, as a comment shows them: by the name they go by, or as a former member.
pub(crate) fn mentioned(name: Option<&str>) -> String {
    format!(
        "@{}",
        name.map_or_else(|| speech::say("feedback-by-a-former-member"), str::to_owned)
    )
}

/// What a piece of feedback says, or that it was deleted where its words were erased as its writer left.
pub(crate) fn said(blocks: &[CommentBlock], erased: bool) -> impl IntoView + use<> {
    let shown = match erased {
        true => vec![html::p().child(speech::said("feedback-erased")).into_any()],
        false => comment(blocks),
    };

    html::div()
        .class("comment")
        .class(("erased", erased))
        .child(shown)
}

/// What a comment says, drawn as a reading copy's text is: never as markup it brought along.
pub fn comment(blocks: &[CommentBlock]) -> Vec<AnyView> {
    blocks
        .iter()
        .map(|block| match block {
            CommentBlock::Paragraph(runs) => html::p().child(runs_of(runs)).into_any(),
            CommentBlock::List { ordered, items } => {
                let items = items
                    .iter()
                    .map(|item| html::li().child(runs_of(item)))
                    .collect::<Vec<_>>();

                if *ordered {
                    html::ol().child(items).into_any()
                } else {
                    html::ul().child(items).into_any()
                }
            }
            CommentBlock::Quote(runs) => html::blockquote().child(runs_of(runs)).into_any(),
        })
        .collect()
}

fn runs_of(runs: &[CommentRun]) -> Vec<AnyView> {
    runs.iter()
        .map(|run| match run {
            CommentRun::Text {
                text,
                emphasis,
                strong,
                link,
            } => {
                let mut shown = text.clone().into_any();
                if *emphasis {
                    shown = html::em().child(shown).into_any();
                }
                if *strong {
                    shown = html::strong().child(shown).into_any();
                }
                match link.as_deref().filter(|link| safe_link(link)) {
                    Some(link) => html::a()
                        .href(link.to_owned())
                        .target("_blank")
                        .rel("noopener noreferrer")
                        .child(shown)
                        .into_any(),
                    None => shown,
                }
            }
            CommentRun::Break => html::br().into_any(),
            CommentRun::Mention {
                who: Who::Account(account),
                name,
                in_project: true,
            } => html::a()
                .class("mention")
                .href(route::person(account))
                .child(mentioned(name.as_deref()))
                .into_any(),
            CommentRun::Mention { name, .. } => html::span()
                .class("mention")
                .child(mentioned(name.as_deref()))
                .into_any(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_piece(id: &str, kind: FeedbackKind) -> Feedback {
        Feedback {
            id: FeedbackId::from(id.to_owned()),
            about: About::ReadingCopy {
                reading_copy: ReadingCopyId::from("copy".to_owned()),
                place: ReadingCopyPlace::Whole,
            },
            kind,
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

    fn a_draft(id: &str, by_you: bool) -> Feedback {
        Feedback {
            draft: true,
            by_you,
            submitted_at: None,
            ..a_piece(id, FeedbackKind::Comment)
        }
    }

    fn named(pieces: &[Feedback]) -> Vec<String> {
        pieces.iter().map(|piece| piece.id.to_string()).collect()
    }

    #[test]
    fn only_your_drafts_are_listed_as_drafts() {
        // given: a draft of yours, one of someone else's, and a comment submitted
        let feedback = [
            a_draft("yours", true),
            a_draft("theirs", false),
            a_piece("given", FeedbackKind::Comment),
        ];

        // expect: only yours is among the drafts
        assert_eq!(named(&drafts_among(&feedback)), ["yours"]);
    }

    #[test]
    fn comments_and_remarks_given_are_listed_apart_without_drafts() {
        // given: a comment and a remark submitted, and a draft
        let feedback = [
            a_piece("comment", FeedbackKind::Comment),
            a_piece("remark", FeedbackKind::Remark),
            a_draft("draft", true),
        ];

        // expect: each kind lists only its own pieces given
        assert_eq!(
            named(&given_among(&feedback, FeedbackKind::Comment)),
            ["comment"]
        );
        assert_eq!(
            named(&given_among(&feedback, FeedbackKind::Remark)),
            ["remark"]
        );
    }

    #[test]
    fn pieces_done_and_not_done_are_told_apart() {
        // given: a piece done and one not
        let pieces = [
            Feedback {
                done: true,
                ..a_piece("done", FeedbackKind::Comment)
            },
            a_piece("open", FeedbackKind::Comment),
        ];

        // expect: each side finds only its own
        assert_eq!(named(&done_among(&pieces, true)), ["done"]);
        assert_eq!(named(&done_among(&pieces, false)), ["open"]);
    }

    #[test]
    fn a_piece_from_the_server_takes_the_place_of_the_one_held_and_a_stranger_is_left_out() {
        // given: two pieces held
        let mut feedback = vec![
            a_piece("first", FeedbackKind::Comment),
            a_piece("second", FeedbackKind::Comment),
        ];

        // when: the second comes back marked done, and one never held comes along
        replaced_in(
            &mut feedback,
            Feedback {
                done: true,
                ..a_piece("second", FeedbackKind::Comment)
            },
        );
        replaced_in(&mut feedback, a_piece("stranger", FeedbackKind::Comment));

        // then: the second is replaced where it stood, and nothing else changed
        assert_eq!(named(&feedback), ["first", "second"]);
        assert!(feedback[1].done);
    }

    #[test]
    fn readers_are_told_each_once_in_the_order_they_first_gave_any() {
        // given: pieces by two readers, mixed
        let pieces = [
            a_piece("ada-1", FeedbackKind::Comment),
            a_piece("bo-1", FeedbackKind::Comment),
            a_piece("ada-2", FeedbackKind::Comment),
        ];
        let writer = |piece: &Feedback| piece.id.to_string()[..2].to_owned();

        // when: the readers are told, and what one of them gave
        let readers = in_order_of_first(&pieces, writer);
        let by_ada = written_by(&pieces, "ad", writer);

        // then: each reader comes once, where they first gave
        assert_eq!(readers, ["ad", "bo"]);
        // and: a reader's own pieces are theirs alone, in their order
        assert_eq!(named(&by_ada), ["ada-1", "ada-2"]);
    }

    #[test]
    fn a_short_passage_is_quoted_whole() {
        // expect: a passage of a few words is quoted as it is
        assert_eq!(shortened("The boats came in"), "The boats came in");
    }

    #[test]
    fn a_long_passage_is_quoted_by_its_beginning_and_its_end_cut_at_words() {
        // given: a passage far longer than is quoted whole
        let passage = "word ".repeat(60) + "and the last words here.";

        // when: it is quoted
        let quoted = shortened(passage.trim());

        // then: it keeps its beginning and its end, whole words only, an ellipsis between
        assert!(quoted.starts_with("word word"), "{quoted}");
        assert!(quoted.ends_with("and the last words here."), "{quoted}");
        assert!(quoted.contains(" \u{2026} "), "{quoted}");
        assert!(
            !quoted.contains("wor \u{2026}") && !quoted.contains("\u{2026} ord"),
            "{quoted}"
        );
        assert!(quoted.chars().count() < 150, "{quoted}");
    }
}
