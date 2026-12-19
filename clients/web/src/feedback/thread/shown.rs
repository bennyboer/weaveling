use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::comment_shown;
use crate::feedback::composer;
use crate::feedback::composer::Composing;
use crate::feedback::followed::FollowedFeedback;
use crate::feedback::mentioning::Mentionable;
use crate::feedback::model::{CommentBlock, CommentRun, FeedbackKind, Reply};
use crate::feedback::piece_shown;
use crate::feedback::service;
use crate::feedback::thread::ReadByGuests;
use crate::feedback::thread::held::Thread;
use crate::feedback::thread::shown_reply::ShownReply;
use crate::icons;
use crate::icons::Icon;
use crate::speech;

/// A thread as it is shown under its piece, for as long as it is: who reads a reply there, and the reply being sent.
/// Built under the piece, it asks for the replies once opened, or once a reply to a remark is begun,
/// so the field knows whether a guest replied, and takes in what is heard on it.
#[derive(Clone, Copy)]
pub(super) struct ShownThread {
    pub(super) thread: Thread,
    pub(super) read_by: StoredValue<ReadByGuests>,
    pub(super) sending: Action<Vec<CommentBlock>, ()>,
}

impl ShownThread {
    pub(super) fn under(thread: Thread, read_by: ReadByGuests) -> Self {
        if read_by.on_a_remark && !read_by.replying_as_a_guest {
            Effect::new(move |_| {
                if thread.writing.get() && !thread.asked.get_untracked() {
                    thread.asked_anew();
                }
            });
        }
        Mentionable::provided_in_thread(
            &thread.root.get_value(),
            Signal::derive(move || thread.writing.get() || thread.changing.with(Option::is_some)),
        );
        Effect::new(move |_| {
            if thread.open.get() && !thread.asked.get_untracked() {
                thread.asked_anew();
            }
        });
        let followed = expect_context::<FollowedFeedback>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_some() {
                thread.heard(&heard);
            }
        });

        Self {
            thread,
            read_by: StoredValue::new(read_by),
            sending: Action::new_local(move |comment: &Vec<CommentBlock>| {
                let (root, comment) = (thread.root.get_value(), comment.clone());

                async move {
                    match service::reply(&root, &comment).await {
                        Ok(sent) => thread.sent(sent),
                        Err(failure) => thread.refused(failure),
                    }
                }
            }),
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        let thread = self.thread;

        html::section()
            .class("thread")
            .attr("aria-label", speech::said("feedback-replies-named"))
            .child((
                html::div()
                    .class("thread-head")
                    .child((move || self.folding(), move || self.replying())),
                thread.failed.shown(),
                move || thread.open.get().then(|| self.replies()),
                move || thread.writing.get().then(|| self.reply_written()),
            ))
    }

    /// What opens the replies, with how many there are, and closes them; none while there are none.
    pub(super) fn folding(self) -> Option<impl IntoView + use<>> {
        let thread = self.thread;

        (thread.counted.get() > 0).then(|| {
            html::button()
                .r#type("button")
                .class("replies-toggle")
                .attr("aria-expanded", move || thread.open.get().to_string())
                .on(ev::click, move |_| thread.fold())
                .child(move || match thread.open.get() {
                    true => speech::say("feedback-hide-replies"),
                    false => replies_counted(thread.counted.get()),
                })
        })
    }

    /// What begins a reply on the comment itself, while none is being written.
    pub(super) fn replying(self) -> Option<impl IntoView + use<>> {
        (!self.thread.writing.get())
            .then(|| replying(self.thread, Vec::new(), "feedback-reply-to-comment"))
    }

    pub(super) fn replies(self) -> impl IntoView {
        let thread = self.thread;

        For(ForProps::builder()
            .each(move || thread.replies.get())
            .key(Clone::clone)
            .children(move |reply| ShownReply::of(reply, thread).view())
            .build())
    }

    /// The reply being written, beginning as begun, and above its button who reads it, where a guest does.
    pub(super) fn reply_written(self) -> impl IntoView {
        let (thread, sending, read_by) = (self.thread, self.sending, self.read_by);

        html::div()
            .class("reply")
            .child(composer::composer(Composing {
                held: thread.quoting.get(),
                kind: FeedbackKind::Comment,
                saved_as: "feedback-send-reply",
                saving: sending.pending().into(),
                save: move |comment| _ = sending.dispatch(comment),
                cancel: move || thread.stop_writing(),
                told_before_saving: move || {
                    let a_guest_replied = thread
                        .replies
                        .with(|replies| replies.iter().any(|reply| reply.by_a_guest));

                    read_by
                        .with_value(|read_by| read_by.said(a_guest_replied))
                        .map(|said| html::p().class("read-by").child(said))
                },
            }))
    }
}

/// What begins a reply: on the comment itself, or on a reply, quoting it, as the thread is flat.
pub(super) fn replying(
    thread: Thread,
    quoting: Vec<CommentBlock>,
    labelled: &'static str,
) -> impl IntoView + use<> {
    html::button()
        .r#type("button")
        .class("reply-to")
        .attr("aria-label", speech::said(labelled))
        .on(ev::click, move |_| thread.begin_reply(quoting.clone()))
        .child((
            icons::mark(Icon::Reply),
            html::span().child(speech::said("feedback-reply")),
        ))
}

/// A reply quoted at the start of one answering it: who wrote it, and what it says of its own,
/// leaving out what it quoted in turn, shortened as passages are; then a line to write on.
pub(super) fn quoted(reply: &Reply) -> Vec<CommentBlock> {
    let said = reply
        .comment
        .iter()
        .flat_map(|block| match block {
            CommentBlock::Paragraph(runs) => vec![runs.clone()],
            CommentBlock::List { items, .. } => items.clone(),
            CommentBlock::Quote(_) => Vec::new(),
        })
        .map(|runs| {
            runs.iter()
                .map(|run| match run {
                    CommentRun::Text { text, .. } => text.clone(),
                    CommentRun::Break => " ".to_owned(),
                    CommentRun::Mention { name, .. } => comment_shown::mentioned(name.as_deref()),
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ");
    let run = |text: String, strong: bool| CommentRun::Text {
        text,
        emphasis: false,
        strong,
        link: None,
    };

    vec![
        CommentBlock::Quote(vec![
            run(
                piece_shown::named(reply.by_you, reply.written_by.as_ref()),
                true,
            ),
            run(": ".to_owned(), false),
            run(piece_shown::shortened(said.trim()), false),
        ]),
        CommentBlock::Paragraph(Vec::new()),
    ]
}

pub(super) fn replies_counted(counted: u32) -> String {
    let mut args = FluentArgs::new();
    args.set("count", counted);

    speech::say_with_args("feedback-replies", &args)
}
