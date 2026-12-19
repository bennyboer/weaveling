use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::feedback::comment_shown;
use crate::feedback::inspected::InspectedFeedback;
use crate::feedback::inspected::held::Inspected;
use crate::feedback::model::{About, Feedback, ReadingCopyPlace};
use crate::feedback::pending::PendingHere;
use crate::feedback::piece_shown;
use crate::feedback::service;
use crate::feedback::thread;
use crate::shared::browser::route;
use crate::speech;

/// A piece given on what is inspected, marked done there by whoever may write and deleted by whoever may;
/// marked done while what is done is put away, it fades before it goes, otherwise it stays where it is.
#[derive(Clone, Copy)]
pub(super) struct InspectedPiece {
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
    pub(super) fn of(piece: Feedback, feedback: InspectedFeedback) -> Self {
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
                                    piece_shown::SETTLED_BEFORE_LEAVING,
                                );
                            }
                            _ = set_timeout(
                                move || feedback.marked(marked),
                                piece_shown::SETTLED_BEFORE_LEAVING + piece_shown::LEAVING_FOR,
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

    pub(super) fn view(self) -> impl IntoView {
        self.piece.with_value(|piece| {
            html::article()
                .class("note")
                .class(("leaving", move || self.leaving.get()))
                .child((
                    piece_shown::who(piece),
                    self.about(),
                    comment_shown::said(&piece.comment, piece.erased),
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
    pub(super) fn about(self) -> AnyView {
        let on_the_whole = self.feedback.inspected.with_value(Inspected::on_the_whole);

        self.piece.with_value(|piece| {
            let About::ReadingCopy { place, .. } = &piece.about;
            match place {
                ReadingCopyPlace::Passage { quote, .. } => html::p()
                    .class("quote")
                    .attr(
                        "title",
                        speech::say_with("feedback-quote", &[("quote", quote.as_str().into())]),
                    )
                    .child(speech::say_with(
                        "feedback-quote",
                        &[("quote", piece_shown::shortened(quote).into())],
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
    pub(super) fn foot(self) -> impl IntoView {
        let allowed = self.feedback.allowed;
        let (yours, done, asked, opened, page) = self.piece.with_value(|piece| {
            let About::ReadingCopy { reading_copy, .. } = &piece.about;
            self.feedback.project.with_value(|project| {
                (
                    piece.by_you,
                    piece.done,
                    piece_shown::deleting_asked_of(piece),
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
            piece_shown::piece_links(page, true),
            move || {
                (yours || allowed.deleting.get()).then(|| {
                    piece_shown::deleting_given(&asked, "feedback-delete-comment", self.deleting)
                })
            },
            piece_shown::done_mark(done, self.shown_done, self.marking_done, allowed.marking),
        ))
    }
}
