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
use crate::problem;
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

/// The feedback on a reading copy as the column holds it, what is being written in it, and what last failed.
#[derive(Clone, Copy)]
struct Column {
    feedback: RwSignal<Vec<Feedback>>,
    writing: RwSignal<Option<Writing>>,
    failed: RwSignal<Option<ApiError>>,
    book: RwSignal<Option<Book>>,
    drawer: Drawer,
    allowed: Allowed,
    remarking: Signal<bool>,
    /// The project, as its pages are addressed, so a piece leads to its own page.
    /// The project a piece's own page lies in; none where the column leads into no project.
    project: StoredValue<Option<String>>,
    /// A piece asked to be shown in the column, as from its mark in the text: the list holding it shows it.
    asked: RwSignal<Option<FeedbackId>>,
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
        let writing = project.to_owned();
        let owning = project.to_owned();

        Self {
            marking: Signal::derive(move || roles.may_write(&writing)),
            deleting: Signal::derive(move || roles.owns(&owning)),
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

/// The feedback on a reading copy, in a drawer on the right: your drafts, which only you see until you submit them,
/// the feedback everyone submitted, and a comment on the whole copy started there.
/// While nothing is said about it, it says so, or shows what it is given for that instead.
pub fn on_reading_copy(
    copy: ReadingCopyId,
    commenting: Commenting,
    drawer: Drawer,
    book: RwSignal<Option<Book>>,
    allowed: Allowed,
    project: Option<String>,
    nothing_said: Option<ViewFn>,
) -> impl IntoView {
    provide_context(thread::Threads::here());
    let column = Column {
        feedback: commenting.feedback,
        writing: commenting.writing,
        failed: RwSignal::new(None),
        book,
        drawer,
        allowed,
        remarking: commenting.remarking,
        project: StoredValue::new(project),
        asked: RwSignal::new(None),
    };
    crate::feedback::column::pointing_at_asked(column);
    Effect::new(move |_| {
        if column.writing.with(Option::is_some) {
            column.failed.set(None);
        }
    });
    {
        let copy = copy.clone();
        let subject = SubjectDTO::ReadingCopy(copy.to_string()).to_string();
        let followed = expect_context::<FollowedFeedback>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_none() || heard.missed {
                asked_anew(copy.clone(), column);
                return;
            }
            let any_gone = column
                .feedback
                .with_untracked(|feedback| feedback.iter().any(|piece| heard.is_gone(&piece.id)));
            if any_gone {
                column
                    .feedback
                    .update(|feedback| feedback.retain(|piece| !heard.is_gone(&piece.id)));
            }
            let changed = heard.changed_on(&subject);
            if changed.is_empty() {
                return;
            }
            leptos::task::spawn_local(async move {
                if let Ok(found) = service::pieces(&changed).await {
                    _ = column.feedback.try_update(|feedback| {
                        followed::taken_in(feedback, &changed, found, true);
                    });
                }
            });
        });
    }
    pointed_at_when_asked(column);
    let drafts = Memo::new(move |_| {
        column.feedback.with(|feedback| {
            feedback
                .iter()
                .filter(|piece| piece.draft && piece.by_you)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    marked_in_the_text(DRAFTS_IN_THE_TEXT, drafts, book);
    let given_of = move |kind: FeedbackKind| {
        Memo::new(move |_| {
            column.feedback.with(|feedback| {
                feedback
                    .iter()
                    .filter(|piece| !piece.draft && piece.kind == kind)
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    };
    let given = given_of(FeedbackKind::Comment);
    let remarks = given_of(FeedbackKind::Remark);
    let given_not_done = Memo::new(move |_| {
        given.with(|given| {
            given
                .iter()
                .filter(|piece| !piece.done)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let given_done = Memo::new(move |_| {
        given.with(|given| {
            given
                .iter()
                .filter(|piece| piece.done)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    marked_in_the_text(GIVEN_IN_THE_TEXT, given_not_done, book);
    marked_in_the_text(DONE_IN_THE_TEXT, given_done, book);
    marked_in_the_text(REMARKS_IN_THE_TEXT, remarks, book);
    let submitting = Action::new_local({
        move |_: &()| {
            let shown: Vec<FeedbackId> = drafts
                .with_untracked(|drafts| drafts.iter().map(|draft| draft.id.clone()).collect());

            async move {
                match service::submit(&shown).await {
                    Ok(submitted) => column.feedback.update(|feedback| {
                        for sent in submitted {
                            if let Some(held) =
                                feedback.iter_mut().find(|piece| piece.id == sent.id)
                            {
                                *held = sent;
                            }
                        }
                    }),
                    Err(failure) => column.failed.set(Some(failure)),
                }
            }
        }
    });
    let any_drafts = Memo::new(move |_| !drafts.with(Vec::is_empty));
    let any_given = Memo::new(move |_| !given.with(Vec::is_empty));
    let any_remarks = Memo::new(move |_| !remarks.with(Vec::is_empty));
    let whole = About::ReadingCopy {
        reading_copy: copy,
        place: ReadingCopyPlace::Whole,
    };
    let marked = move || {
        let pieces: Vec<Feedback> = given.with_untracked(|given| {
            remarks.with_untracked(|remarks| given.iter().chain(remarks).cloned().collect())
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
    let card = under_the_mark::card_on_the_marks(Marks {
        text: ".reading-view .book",
        marked,
        resting: CARD_AFTER,
        actions: move |piece: Feedback| {
            html::button()
                .r#type("button")
                .class("open-in-column")
                .on(ev::click, move |_| shown_in_the_column(&piece.id, column))
                .child(speech::said("mark-card-open"))
                .into_any()
        },
        tapped: move |piece: Feedback| shown_in_the_column(&piece.id, column),
    });

    (
        card,
        drawer::drawer(
            drawer,
            Edge::Right,
            || speech::say("feedback"),
            Inside {
                id: FEEDBACK,
                named: speech::said("feedback").into(),
                called: "feedback",
                head: html::p().class("tally").child(speech::said("feedback")),
                body: (
                    move || match column.writing.get() {
                        Some(Writing::New(about, kind)) => {
                            untrack(|| a_new_draft(about, kind, column)).into_any()
                        }
                        _ => on_the_whole(whole.clone(), column).into_any(),
                    },
                    move || column.failed.get().map(problem::problem),
                    move || {
                        let nothing = drafts.with(Vec::is_empty)
                            && given.with(Vec::is_empty)
                            && remarks.with(Vec::is_empty)
                            && column.writing.with(Option::is_none);

                        nothing.then(|| match &nothing_said {
                            Some(shown) => shown.run(),
                            None => html::p()
                                .class("nothing-yet")
                                .child(speech::said("feedback-nothing-yet"))
                                .into_any(),
                        })
                    },
                    move || {
                        any_drafts
                            .get()
                            .then(|| your_drafts(drafts, submitting, column))
                    },
                    move || any_remarks.get().then(|| remarks_given(remarks, column)),
                    move || any_given.get().then(|| given_feedback(given, column)),
                ),
            },
        ),
    )
}

/// How long the pointer rests on a mark in a copy before the card with its feedback shows.
const CARD_AFTER: Duration = Duration::from_millis(400);

/// How many frames a piece asked to be shown may take to be drawn in the column, about a second.
const DRAWN_WITHIN: u32 = 60;

/// Opens the column at a piece of feedback, the list holding it showing it, and points it out there
/// as soon as it is drawn, as the column may first open, unfold or turn to what is done.
/// The column points it out itself, as the card that asks for it goes at once, and what it began with it.
fn shown_in_the_column(piece: &FeedbackId, column: Column) {
    column.drawer.open();
    column.asked.set(Some(piece.clone()));
}

/// Points out each piece asked to be shown in the column, once it is drawn there.
fn pointing_at_asked(column: Column) {
    Effect::new(move |_| {
        if let Some(piece) = column.asked.get() {
            crate::feedback::column::pointed_at_once_drawn(piece, DRAWN_WITHIN);
        }
    });
}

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

/// Where a piece asked to be shown lies in this list, the list unfolds and shows what it is among: done or not done.
fn showing_asked(
    pieces: Memo<Vec<Feedback>>,
    showing: RwSignal<Showing>,
    open: RwSignal<bool>,
    column: Column,
) {
    Effect::new(move |_| {
        let Some(asked) = column.asked.get() else {
            return;
        };
        let done = pieces.with_untracked(|pieces| {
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
            if showing.get_untracked() != wanted {
                showing.set(wanted);
            }
            if !open.get_untracked() {
                open.set(true);
            }
        }
    });
}

/// What begins feedback on the whole copy: a comment, and beside it a remark for whoever may leave one.
fn on_the_whole(whole: About, column: Column) -> impl IntoView {
    let begun = move |kind: FeedbackKind| {
        let whole = whole.clone();

        move |_| column.writing.set(Some(Writing::New(whole.clone(), kind)))
    };
    let comment = begun(FeedbackKind::Comment);
    let remark = begun(FeedbackKind::Remark);

    move || match column.remarking.get() {
        false => html::button()
            .r#type("button")
            .class("comment-on")
            .on(ev::click, comment.clone())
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
                    html::button()
                        .r#type("button")
                        .class("comment-on")
                        .attr("aria-label", speech::said("feedback-comment-on-whole"))
                        .on(ev::click, comment.clone())
                        .child((
                            icons::mark(Icon::Comment),
                            html::span().child(speech::said("feedback-comment-on-passage")),
                        )),
                    html::button()
                        .r#type("button")
                        .class("comment-on remark")
                        .attr("aria-label", speech::said("feedback-remark-on-whole"))
                        .on(ev::click, remark.clone())
                        .child((
                            icons::mark(Icon::Remark),
                            html::span().child(speech::said("feedback-remark-on-passage")),
                        )),
                )),
            ))
            .into_any(),
    }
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

/// Asks for the copy's feedback anew: everyone's submitted, then your drafts.
fn asked_anew(copy: ReadingCopyId, column: Column) {
    leptos::task::spawn_local(async move {
        let asked = Asked::in_copy(&copy);
        let found = match service::submitted(&asked, None).await {
            Ok(mut found) => service::drafts(&asked).await.map(|drafts| {
                found.extend(drafts);
                found
            }),
            Err(failure) => Err(failure),
        };
        match found {
            Ok(found) => _ = column.feedback.try_set(found),
            Err(failure) => _ = column.failed.try_set(Some(failure)),
        }
    });
}

/// Where the copy was opened at a piece of its feedback (`?feedback=`), as from the writing view or a mail,
/// brings that piece's place into sight once the feedback and the text are there, and makes it pulse;
/// a reply opens the column at its thread, pointed out there, its piece's place only brought into sight,
/// so pointing at it does not end the reply's pulse.
fn pointed_at_when_asked(column: Column) {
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
                column.drawer.open();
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
        let place = column.feedback.with(|feedback| {
            feedback
                .iter()
                .find(|piece| piece.id == asked)
                .map(|piece| piece.about.clone())
        });
        let Some(About::ReadingCopy { place, .. }) = place else {
            return false;
        };
        if column.book.with(Option::is_none) {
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

/// Your drafts in a dashed box, with the button that submits them all together.
fn your_drafts(
    drafts: Memo<Vec<Feedback>>,
    submitting: Action<(), ()>,
    column: Column,
) -> impl IntoView {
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
            For(ForProps::builder()
                .each(move || drafts.get())
                .key(|draft| draft.clone())
                .children(move |draft| a_note(draft, column))
                .build()),
            html::button()
                .r#type("button")
                .class("submit")
                .disabled(move || submitting.pending().get())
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
                    view! { <Portal>{submitting_asked(drafts, submitting, asking)}</Portal> }
                })
            },
        ))
}

/// Asks before your drafts are submitted, as once submitted everyone in the project sees them.
fn submitting_asked(
    drafts: Memo<Vec<Feedback>>,
    submitting: Action<(), ()>,
    asking: RwSignal<bool>,
) -> impl IntoView {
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
                        submitting.dispatch(());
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

/// The feedback everyone submitted, under its count, shown as chosen.
fn given_feedback(given: Memo<Vec<Feedback>>, column: Column) -> impl IntoView {
    let showing = RwSignal::new(Showing::NotDone);
    let done =
        Memo::new(move |_| given.with(|given| given.iter().filter(|piece| piece.done).count()));
    let open = RwSignal::new(true);
    showing_asked(given, showing, open, column);

    html::section()
        .class("given")
        .attr("aria-label", speech::said("feedback-given-named"))
        .child((
            folding(
                move || {
                    speech::say_about("feedback-given", "count", &given.with(Vec::len).to_string())
                },
                open,
            ),
            move || {
                open.get().then(|| {
                    shown_as_chosen(given, showing, done, column.allowed.seeing_others, column)
                })
            },
        ))
}

/// Feedback given, as chosen: the choice of what is shown, and what it shows;
/// each reader's together only where it is offered.
fn shown_as_chosen(
    given: Memo<Vec<Feedback>>,
    showing: RwSignal<Showing>,
    done: Memo<usize>,
    offered_by_reader: bool,
    column: Column,
) -> impl IntoView {
    let choice = move |shown: Showing, said: Signal<String>| {
        crate::button_group::group_button(
            Signal::derive(move || showing.get() == shown),
            move || showing.set(shown),
            said,
            None,
        )
    };

    (
        html::div()
            .class("showing")
            .child(crate::button_group::button_group(
                speech::said("feedback-showing"),
                (
                    choice(
                        Showing::NotDone,
                        Signal::derive(move || {
                            counted("feedback-not-done", given.with(Vec::len) - done.get())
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
                ),
            )),
        move || match showing.get() {
            Showing::ByReader => by_reader(given, column).into_any(),
            kept => {
                let wanted = kept == Showing::Done;
                let shown = Memo::new(move |_| {
                    given.with(|given| {
                        given
                            .iter()
                            .filter(|piece| piece.done == wanted)
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                });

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
                    notes(shown, column),
                )
                    .into_any()
            }
        },
    )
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
fn remarks_given(remarks: Memo<Vec<Feedback>>, column: Column) -> impl IntoView {
    let open = RwSignal::new(true);
    let showing = RwSignal::new(Showing::NotDone);
    showing_asked(remarks, showing, open, column);
    let done = Memo::new(move |_| {
        remarks.with(|remarks| remarks.iter().filter(|remark| remark.done).count())
    });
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
                move || speech::say_about(title, "count", &remarks.with(Vec::len).to_string()),
                open,
            ),
            move || {
                open.get().then(|| match column.allowed.marking.get() {
                    true => shown_as_chosen(remarks, showing, done, false, column).into_any(),
                    false => notes(remarks, column).into_any(),
                })
            },
        ))
}

fn notes(shown: Memo<Vec<Feedback>>, column: Column) -> impl IntoView {
    For(ForProps::builder()
        .each(move || shown.get())
        .key(|piece| piece.clone())
        .children(move |piece| a_note(piece, column))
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

/// Each reader's feedback together, under their name, in the order they first gave any.
fn by_reader(given: Memo<Vec<Feedback>>, column: Column) -> impl IntoView {
    let readers = Memo::new(move |_| {
        given.with(|given| {
            let mut readers: Vec<String> = Vec::new();
            for piece in given {
                let writer = writer_of(piece);
                if !readers.contains(&writer) {
                    readers.push(writer);
                }
            }

            readers
        })
    });

    For(ForProps::builder()
        .each(move || readers.get())
        .key(Clone::clone)
        .children(move |reader| {
            let named = reader.clone();
            let theirs = Memo::new(move |_| {
                given.with(|given| {
                    given
                        .iter()
                        .filter(|piece| writer_of(piece) == named)
                        .cloned()
                        .collect::<Vec<_>>()
                })
            });

            html::section()
                .class("reader")
                .attr("aria-label", reader.clone())
                .child((html::h3().child(reader), notes(theirs, column)))
        })
        .build())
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
fn a_new_draft(about: About, kind: FeedbackKind, column: Column) -> impl IntoView {
    let drafting = Action::new_local({
        let about = about.clone();

        move |comment: &Vec<CommentBlock>| {
            let about = about.clone();
            let comment = comment.clone();

            async move {
                match service::draft(&about, kind, &comment).await {
                    Ok(drafted) => {
                        column.failed.set(None);
                        column.feedback.update(|feedback| feedback.push(drafted));
                        column.writing.set(None);
                    }
                    Err(failure) => column.failed.set(Some(failure)),
                }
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
            about_shown(&about, column),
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
                move || column.writing.set(None),
                (),
            ),
        ))
}

/// A piece of feedback in the column: a draft of yours, or feedback submitted, with who gave it and when;
/// your own may be changed and deleted.
fn a_note(piece: Feedback, column: Column) -> impl IntoView {
    let id = piece.id.clone();
    let deleting = Action::new_local({
        let id = id.clone();

        move |_: &()| {
            let id = id.clone();

            async move {
                match service::delete(&id).await {
                    Ok(()) => column
                        .feedback
                        .update(|feedback| feedback.retain(|piece| piece.id != id)),
                    Err(failure) => column.failed.set(Some(failure)),
                }
            }
        }
    });
    let rewriting = Action::new_local({
        let id = id.clone();

        move |comment: &Vec<CommentBlock>| {
            let id = id.clone();
            let comment = comment.clone();

            async move {
                match service::rewrite(&id, &comment).await {
                    Ok(rewritten) => {
                        column.failed.set(None);
                        column.feedback.update(|feedback| {
                            if let Some(held) = feedback.iter_mut().find(|piece| piece.id == id) {
                                *held = rewritten;
                            }
                        });
                        column.writing.set(None);
                    }
                    Err(failure) => column.failed.set(Some(failure)),
                }
            }
        }
    });
    let being_changed = {
        let id = id.clone();

        Memo::new(move |_| column.writing.get() == Some(Writing::Changed(id.clone())))
    };
    let done = piece.done;
    let shown_done = RwSignal::new(done);
    let leaving = RwSignal::new(false);
    let marking_done = Action::new_local({
        let id = id.clone();

        move |marked_done: &bool| {
            let id = id.clone();
            let marked_done = *marked_done;
            shown_done.set(marked_done);

            async move {
                match service::mark_done(&id, marked_done).await {
                    Ok(marked) => {
                        let moved = move || {
                            column.feedback.update(|feedback| {
                                if let Some(held) = feedback.iter_mut().find(|piece| piece.id == id)
                                {
                                    *held = marked;
                                }
                            });
                        };
                        _ = set_timeout(move || _ = leaving.try_set(true), SETTLED_BEFORE_LEAVING);
                        _ = set_timeout(moved, SETTLED_BEFORE_LEAVING + LEAVING_FOR);
                    }
                    Err(failure) => {
                        shown_done.set(done);
                        column.failed.set(Some(failure));
                    }
                }
            }
        }
    });
    let given = !piece.draft;
    let kind = piece.kind;
    let remark = kind == FeedbackKind::Remark;
    let root = piece.id.clone();
    let replies = piece.replies;
    let held = piece.comment.clone();
    let erased = piece.erased;
    let yours = piece.by_you;
    let asked = deleting_asked_of(&piece);
    let (change, delete) = match piece.draft {
        true => ("feedback-change-draft", "feedback-delete-draft"),
        false => ("feedback-change-comment", "feedback-delete-comment"),
    };

    html::article()
        .class("note")
        .class(("draft", piece.draft))
        .class(("remark", remark))
        .class(("leaving", move || leaving.get()))
        .attr("data-feedback", id.to_string())
        .child((
            (!piece.draft).then(|| who(&piece)),
            (remark && piece.draft).then(remark_mark),
            about_shown(&piece.about, column),
            move || match being_changed.get() {
                true => composer::composer(
                    held.clone(),
                    kind,
                    "feedback-save-draft",
                    rewriting.pending().into(),
                    move |comment| _ = rewriting.dispatch(comment),
                    move || column.writing.set(None),
                    (),
                )
                .into_any(),
                false => {
                    let id = id.clone();
                    let asked = asked.clone();
                    let page = column
                        .project
                        .get_value()
                        .map(|project| route::feedback_piece(&project, &id));

                    (
                        said(&held, erased),
                        html::div().class("note-foot").child((
                            yours.then(|| {
                                html::div().class("note-actions").child((
                                    html::button()
                                        .r#type("button")
                                        .attr("aria-label", speech::said(change))
                                        .on(ev::click, move |_| {
                                            column.writing.set(Some(Writing::Changed(id.clone())));
                                        })
                                        .child(speech::said("feedback-change")),
                                    match given {
                                        true => deleting_given(
                                            &asked,
                                            "feedback-delete-comment",
                                            deleting,
                                        )
                                        .into_any(),
                                        false => html::button()
                                            .r#type("button")
                                            .attr("aria-label", speech::said(delete))
                                            .disabled(move || deleting.pending().get())
                                            .on(ev::click, move |_| _ = deleting.dispatch(()))
                                            .child(speech::said("feedback-delete"))
                                            .into_any(),
                                    },
                                ))
                            }),
                            (given && !yours).then_some(move || {
                                column.allowed.deleting.get().then(|| {
                                    html::div().class("note-actions").child(deleting_given(
                                        &asked,
                                        "feedback-delete-comment",
                                        deleting,
                                    ))
                                })
                            }),
                            page.filter(|_| given).map(|page| piece_links(page, true)),
                            (given && (!remark || column.allowed.seeing_others)).then(|| {
                                done_mark(done, shown_done, marking_done, column.allowed.marking)
                            }),
                        )),
                    )
                        .into_any()
                }
            },
            given.then(|| {
                thread::thread(
                    root.clone(),
                    replies,
                    thread::ReadByGuests::of(&piece, !column.allowed.seeing_others),
                )
            }),
        ))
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
    let asked = asked.to_owned();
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
                let asked = asked.clone();

                view! { <Portal>{deleting_asked(asked.clone(), deleting, asking)}</Portal> }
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
fn about_shown(about: &About, column: Column) -> impl IntoView + use<> {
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
