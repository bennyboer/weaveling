use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::comments::comment_shown;
use crate::comments::inspected::InspectedComments;
use crate::comments::inspected::held::Inspected;
use crate::comments::model::Comment;
use crate::comments::pending::PendingHere;
use crate::comments::piece_shown;
use crate::comments::service;
use crate::comments::thread;
use crate::comments::trashing::Trashing;
use crate::shared::browser::route;
use crate::speech;

/// A piece given on what is inspected, marked done there by whoever may write and deleted by whoever may;
/// marked done while what is done is put away, it fades before it goes, otherwise it stays where it is.
#[derive(Clone, Copy)]
pub(super) struct InspectedPiece {
    piece: StoredValue<Comment>,
    comments: InspectedComments,
    marking_done: Action<bool, ()>,
    deleting: Action<(), ()>,
    /// Whether it shows as done: at once when marked, back as it was if marking failed.
    shown_done: RwSignal<bool>,
    /// Whether it is leaving, once marked done while what is done is put away.
    leaving: RwSignal<bool>,
}

impl InspectedPiece {
    pub(super) fn of(piece: Comment, comments: InspectedComments) -> Self {
        let done = piece.done;
        let shown_done = RwSignal::new(done);
        let leaving = RwSignal::new(false);
        let counted_again = use_context::<PendingHere>();
        let trashing = Trashing::here();
        let piece = StoredValue::new(piece);
        let id = move || piece.with_value(|piece| piece.id.clone());

        Self {
            piece,
            comments,
            marking_done: Action::new_local(move |marked_done: &bool| {
                let (id, marked_done) = (id(), *marked_done);
                shown_done.set(marked_done);

                async move {
                    match service::mark_done(&id, marked_done).await {
                        Ok(marked) => {
                            if let Some(not_done) = counted_again {
                                not_done.again();
                            }
                            if marked_done && !comments.showing_done.get_untracked() {
                                _ = set_timeout(
                                    move || _ = leaving.try_set(true),
                                    piece_shown::SETTLED_BEFORE_LEAVING,
                                );
                            }
                            _ = set_timeout(
                                move || comments.marked(marked),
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
                        if let Some(not_done) = counted_again {
                            not_done.again();
                        }
                        comments.deleted(&id);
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

    pub(super) fn view(self) -> impl IntoView {
        self.piece.with_value(|piece| {
            html::article()
                .class("note")
                .class(("leaving", move || self.leaving.get()))
                .child((
                    piece_shown::who(piece),
                    self.about(),
                    comment_shown::said(&piece.text, piece.erased),
                    self.in_reading_copy(),
                    self.foot(),
                    thread::thread(
                        piece.id.clone(),
                        piece.replies,
                        thread::ReadByGuests::of(piece, false),
                    ),
                ))
        })
    }

    /// What it was given on: a quote of its passage, or the scene or section as a whole.
    pub(super) fn about(self) -> AnyView {
        let on_the_whole = self.comments.inspected.with_value(Inspected::on_the_whole);

        self.piece.with_value(|piece| match piece.about.quote() {
            Some(quote) => html::p()
                .class("quote")
                .attr(
                    "title",
                    speech::say_with("comments-quote", &[("quote", quote.into())]),
                )
                .child(speech::say_with(
                    "comments-quote",
                    &[("quote", piece_shown::shortened(quote).into())],
                ))
                .into_any(),
            None => html::p()
                .class("on")
                .child(speech::said(on_the_whole))
                .into_any(),
        })
    }

    /// Where a piece given in a copy was given, named, and where it opens there; nothing for one on the live work.
    fn in_reading_copy(self) -> Option<impl IntoView + use<>> {
        let copies = self.comments.copies;
        let (reading_copy, opened) = self.piece.with_value(|piece| {
            let (reading_copy, _) = piece.about.in_reading_copy()?;
            let opened = self.comments.project.with_value(|project| {
                route::comment_in_reading_copy(project, reading_copy, &piece.id)
            });

            Some((reading_copy.clone(), opened))
        })?;

        Some(
            html::div().class("in-copy").child((
                html::span().child(move || {
                    copies.get().and_then(|copies| {
                        copies
                            .iter()
                            .find(|listed| listed.id == reading_copy)
                            .map(|listed| {
                                speech::say_with(
                                    "comments-in-copy",
                                    &[("copy", listed.name.as_str().into())],
                                )
                            })
                    })
                }),
                html::a()
                    .class("open-in-copy")
                    .href(opened)
                    .child(speech::said("comments-open-in-copy")),
            )),
        )
    }

    /// Under what it says: what leads to its page, deleting it, and its mark done.
    pub(super) fn foot(self) -> impl IntoView {
        let allowed = self.comments.allowed;
        let (yours, done, page) = self.piece.with_value(|piece| {
            self.comments.project.with_value(|project| {
                (piece.by_you, piece.done, route::comment(project, &piece.id))
            })
        });

        html::div().class("note-foot").child((
            piece_shown::piece_links(page, true),
            move || {
                (yours || allowed.deleting.get())
                    .then(|| piece_shown::trashing_given("comments-delete-comment", self.deleting))
            },
            piece_shown::done_mark(done, self.shown_done, self.marking_done, allowed.marking),
        ))
    }
}
