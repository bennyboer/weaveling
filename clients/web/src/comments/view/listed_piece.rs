use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::comments::comment_shown;
use crate::comments::model::Comment;
use crate::comments::piece_shown;
use crate::comments::service;
use crate::comments::thread;
use crate::comments::trashing::Trashing;
use crate::comments::view::CommentsView;
use crate::comments::view::chosen::Showing;
use crate::comments::view::told;
use crate::shared::browser::route;

/// A piece listed in the comments view, with who gave it, when, in which copy and on what;
/// marked done there by whoever may write, deleted by whoever wrote it or owns the project,
/// and leaving the list once marked where what is shown no longer holds it.
#[derive(Clone, Copy)]
pub(super) struct ListedPiece {
    piece: StoredValue<Comment>,
    shown_in: CommentsView,
    marking_done: Action<bool, ()>,
    deleting: Action<(), ()>,
    /// Whether it shows as done: at once when marked, back as it was if marking failed.
    shown_done: RwSignal<bool>,
    /// Whether it is leaving the list, once marked done or not done, before it goes.
    leaving: RwSignal<bool>,
}

impl ListedPiece {
    pub(super) fn of(piece: Comment, shown_in: CommentsView) -> Self {
        let done = piece.done;
        let shown_done = RwSignal::new(done);
        let leaving = RwSignal::new(false);
        let piece = StoredValue::new(piece);
        let id = move || piece.with_value(|piece| piece.id.clone());
        let listed = shown_in.listed;
        let showing = shown_in.chosen.showing;
        let trashing = Trashing::here();

        Self {
            piece,
            shown_in,
            marking_done: Action::new_local(move |marked_done: &bool| {
                let (id, marked_done) = (id(), *marked_done);
                shown_done.set(marked_done);

                async move {
                    match service::mark_done(&id, marked_done).await {
                        Ok(marked) => {
                            let goes = showing.get_untracked() != Showing::All;
                            if goes {
                                _ = set_timeout(
                                    move || _ = leaving.try_set(true),
                                    piece_shown::SETTLED_BEFORE_LEAVING,
                                );
                            }
                            _ = set_timeout(
                                move || listed.marked(marked, goes),
                                piece_shown::SETTLED_BEFORE_LEAVING + piece_shown::LEAVING_FOR,
                            );
                        }
                        Err(_) => shown_done.set(done),
                    }
                }
            }),
            deleting: Action::new_local(move |_: &()| {
                let (id, trashing) = (id(), trashing.clone());

                async move {
                    if service::delete(&id).await.is_ok() {
                        listed.deleted(&id);
                        if let Some(trashing) = trashing {
                            trashing.tell("comments-trashed", &id, || {});
                        }
                    }
                }
            }),
            shown_done,
            leaving,
        }
    }

    /// Its own page, under the project.
    pub(super) fn page(self) -> String {
        self.shown_in.slug.with_value(|project| {
            self.piece
                .with_value(|piece| route::comment(project, &piece.id))
        })
    }

    pub(super) fn view(self) -> impl IntoView {
        let (about, said_on, opened) = self.piece.with_value(|piece| {
            self.shown_in.slug.with_value(|project| {
                told::told_of(
                    piece,
                    project,
                    self.shown_in.copies,
                    self.shown_in.chosen.work,
                )
            })
        });

        self.piece.with_value(|piece| {
            html::article()
                .class("note")
                .class(("leaving", move || self.leaving.get()))
                .child((
                    html::div()
                        .class("meta")
                        .child((piece_shown::who_leading_to(piece, self.page()), about)),
                    said_on,
                    comment_shown::said(&piece.text, piece.erased),
                    self.foot(opened),
                    thread::thread(
                        piece.id.clone(),
                        piece.replies,
                        thread::ReadByGuests::of(piece, false),
                    ),
                ))
        })
    }

    /// Under what it says: where it opens, what leads to its page, deleting it, and its mark done.
    pub(super) fn foot(self, opened: AnyView) -> impl IntoView {
        let allowed = self.shown_in.allowed;
        let (yours, done) = self.piece.with_value(|piece| (piece.by_you, piece.done));

        html::div().class("note-foot").child((
            opened,
            piece_shown::piece_links(self.page(), true),
            move || {
                (yours || allowed.deleting.get())
                    .then(|| piece_shown::trashing_given("comments-delete-comment", self.deleting))
            },
            piece_shown::done_mark(done, self.shown_done, self.marking_done, allowed.marking),
        ))
    }
}
