use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::comment_shown;
use crate::comments::composer;
use crate::comments::composer::Composing;
use crate::comments::model::{CommentBlock, CommentId, Reply};
use crate::comments::piece_shown;
use crate::comments::piece_shown::{Byline, Marked};
use crate::comments::service;
use crate::comments::thread::held::Thread;
use crate::comments::thread::shown;
use crate::readings;
use crate::speech;

/// A reply in its thread, with who sent it and when; yours may be changed, and deleted once asked.
#[derive(Clone, Copy)]
pub(super) struct ShownReply {
    pub(super) reply: StoredValue<Reply>,
    pub(super) thread: Thread,
    pub(super) deleting: Action<(), ()>,
    pub(super) rewriting: Action<Vec<CommentBlock>, ()>,
}

impl ShownReply {
    pub(super) fn of(reply: Reply, thread: Thread) -> Self {
        let reply = StoredValue::new(reply);
        let id = move || reply.with_value(|reply| reply.id.clone());

        Self {
            reply,
            thread,
            deleting: Action::new_local(move |_: &()| {
                let held = reply.get_value();

                async move {
                    match service::delete(&held.id).await {
                        Ok(()) if thread.trashes() => thread.trashed(held),
                        Ok(()) => thread.deleted(&held.id),
                        Err(failure) => thread.refused(failure),
                    }
                }
            }),
            rewriting: Action::new_local(move |comment: &Vec<CommentBlock>| {
                let (id, comment) = (id(), comment.clone());

                async move {
                    match service::rewrite_reply(&id, &comment).await {
                        Ok(rewritten) => thread.rewritten(rewritten),
                        Err(failure) => thread.refused(failure),
                    }
                }
            }),
        }
    }

    pub(super) fn id(self) -> CommentId {
        self.reply.with_value(|reply| reply.id.clone())
    }

    pub(super) fn view(self) -> impl IntoView {
        let being_changed = Memo::new(move |_| self.thread.being_changed(&self.id()));
        let drawn = NodeRef::<html::Article>::new();
        self.point_out_once_drawn(drawn);

        self.reply.with_value(|reply| {
            html::article()
                .node_ref(drawn)
                .class("reply")
                .attr("data-comments", reply.id.to_string())
                .child((
                    piece_shown::who_wrote(Byline {
                        writer: (!reply.erased)
                            .then(|| piece_shown::named(reply.by_you, reply.written_by.as_ref())),
                        marked: Marked {
                            a_guest: reply.by_a_guest && !reply.by_you,
                            seen: None,
                        },
                        at: reply.written_at,
                        edited: reply.edited,
                        page: None,
                    }),
                    move || match being_changed.get() {
                        true => self.rewritten().into_any(),
                        false => self.shown().into_any(),
                    },
                ))
        })
    }

    /// Brings it into sight and makes it pulse once drawn, where its thread was opened at it.
    pub(super) fn point_out_once_drawn(self, drawn: NodeRef<html::Article>) {
        let thread = self.thread;
        Effect::new(move |_| {
            if let Some(element) = drawn.get()
                && self.reply.with_value(|reply| {
                    thread
                        .pointed_out
                        .with(|pointed| pointed.as_ref() == Some(&reply.id))
                })
            {
                thread.pointed_out.set(None);
                readings::pointing::pulse(element.into());
            }
        });
    }

    /// What it says open to be changed, in place of what it says.
    pub(super) fn rewritten(self) -> impl IntoView {
        let (thread, rewriting) = (self.thread, self.rewriting);

        composer::composer(Composing {
            held: self.reply.with_value(|reply| reply.text.clone()),
            saved_as: "comments-save-reply",
            saving: rewriting.pending().into(),
            save: move |comment| _ = rewriting.dispatch(comment),
            cancel: move || thread.stop_changing(),
            told_before_saving: (),
        })
    }

    /// What it says, and under it replying to it and, on yours, changing and deleting it.
    pub(super) fn shown(self) -> impl IntoView {
        let (erased, yours) = self.reply.with_value(|reply| (reply.erased, reply.by_you));

        (
            self.reply
                .with_value(|reply| comment_shown::said(&reply.text, reply.erased)),
            html::div().class("note-actions").child((
                (!erased).then(|| {
                    shown::replying(
                        self.thread,
                        self.reply.with_value(shown::quoted),
                        "comments-reply-to-reply",
                    )
                }),
                yours.then(|| self.your_actions()),
            )),
        )
    }

    pub(super) fn your_actions(self) -> impl IntoView {
        (
            html::button()
                .r#type("button")
                .attr("aria-label", speech::said("comments-change-reply"))
                .on(ev::click, move |_| self.thread.change(self.id()))
                .child(speech::said("comments-change")),
            match self.thread.trashes() {
                true => {
                    piece_shown::trashing_given("comments-delete-reply", self.deleting).into_any()
                }
                false => piece_shown::deleting_given(
                    &speech::say("comments-delete-reply-asked"),
                    "comments-delete-reply",
                    self.deleting,
                )
                .into_any(),
            },
        )
    }
}
