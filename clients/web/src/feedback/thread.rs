use std::collections::HashMap;

use feedback_contract::SubjectDTO;
use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::column;
use crate::feedback::composer;
use crate::feedback::followed::{FollowedFeedback, Heard};
use crate::feedback::mentioning::Mentionable;
use crate::feedback::model::{CommentBlock, CommentRun, Feedback, FeedbackId, FeedbackKind, Reply};
use crate::feedback::service;
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
use crate::problem::Refused;
use crate::readings;
use crate::speech;

/// The threads shown in one place, the column, the feedback view or an inspector, each kept by the piece it is on.
/// So a thread stays as it was, open and with its replies, while the note it is under is drawn again as its piece changes.
#[derive(Clone, Copy)]
pub struct Threads {
    kept: StoredValue<HashMap<FeedbackId, Thread>>,
    owner: StoredValue<Owner>,
}

impl Threads {
    /// Threads kept for as long as the place they are shown in.
    pub fn here() -> Self {
        Self {
            kept: StoredValue::new(HashMap::new()),
            owner: StoredValue::new(
                Owner::current().expect("threads are kept where something is shown"),
            ),
        }
    }

    /// Opens the thread on a piece, a reply in it pointed out once it is drawn, as a link to the reply asks.
    pub fn opened_at(self, root: FeedbackId, counted: u32, reply: FeedbackId) {
        let thread = self.of(root, counted);
        thread.open.set(true);
        thread.pointed_out.set(Some(reply));
    }

    /// The thread on a piece, as it was if it was shown before; until its replies are asked for,
    /// it takes the count the piece was listed with.
    fn of(self, root: FeedbackId, counted: u32) -> Thread {
        if let Some(thread) = self.kept.with_value(|kept| kept.get(&root).copied()) {
            if !thread.asked.get_untracked() {
                thread.counted.set(counted);
            }
            return thread;
        }
        let thread = self
            .owner
            .get_value()
            .with(|| Thread::on(root.clone(), counted));
        self.kept.update_value(|kept| {
            kept.insert(root, thread);
        });

        thread
    }
}

/// A thread under a piece given, its root, and what is going on in it:
/// its replies once asked for, how many there are, whether it is open, and which of yours is being changed.
#[derive(Clone, Copy)]
struct Thread {
    root: StoredValue<FeedbackId>,
    /// Whether its replies were asked for, so it holds them all and takes in what changes.
    asked: RwSignal<bool>,
    replies: RwSignal<Vec<Reply>>,
    counted: RwSignal<u32>,
    open: RwSignal<bool>,
    writing: RwSignal<bool>,
    /// What a reply being begun holds at first: nothing, or the reply it answers, quoted.
    quoting: RwSignal<Vec<CommentBlock>>,
    changing: RwSignal<Option<FeedbackId>>,
    failed: Refused,
    /// The reply to bring into sight and point out once it is drawn, as its own page asks.
    pointed_out: RwSignal<Option<FeedbackId>>,
}

impl Thread {
    fn on(root: FeedbackId, counted: u32) -> Self {
        Self {
            root: StoredValue::new(root),
            asked: RwSignal::new(false),
            replies: RwSignal::new(Vec::new()),
            counted: RwSignal::new(counted),
            open: RwSignal::new(false),
            writing: RwSignal::new(false),
            quoting: RwSignal::new(Vec::new()),
            changing: RwSignal::new(None),
            failed: Refused::new(),
            pointed_out: RwSignal::new(None),
        }
    }

    /// Asks for its replies, all of them, in the order sent.
    fn asked_anew(self) {
        self.asked.set(true);
        let root = self.root.get_value();
        leptos::task::spawn_local(async move {
            match service::thread(&root).await {
                Ok(replies) => {
                    _ = self.replies.try_set(replies);
                    self.recounted();
                }
                Err(failure) => self.failed.tell(failure),
            }
        });
    }

    /// Its count, as many replies as it holds.
    fn recounted(self) {
        let held = self.replies.with_untracked(Vec::len);
        _ = self
            .counted
            .try_set(u32::try_from(held).unwrap_or(u32::MAX));
    }

    /// Takes in what was heard on it: once its replies were asked for, those changed are asked for again
    /// and those gone let go of, or all of them again after a break; until then only its count is asked for.
    fn heard(self, heard: &Heard) {
        let on_it = SubjectDTO::Feedback(self.root.get_value().to_string()).to_string();
        let changed = heard.changed_on(&on_it);
        let gone = heard.gone_on(&on_it);
        if changed.is_empty() && gone.is_empty() && !heard.missed {
            return;
        }
        if !self.asked.get_untracked() {
            let root = self.root.get_value();
            leptos::task::spawn_local(async move {
                if let Ok(counted) = service::replies_counted(&root).await {
                    _ = self.counted.try_set(counted);
                }
            });
            return;
        }
        if heard.missed {
            self.asked_anew();
            return;
        }
        self.replies
            .update(|replies| replies.retain(|reply| !gone.contains(&reply.id)));
        self.recounted();
        if changed.is_empty() {
            return;
        }
        leptos::task::spawn_local(async move {
            if let Ok(found) = service::replies(&changed).await {
                _ = self.replies.try_update(|replies| {
                    crate::feedback::thread::taken_in(replies, &changed, found);
                });
                self.recounted();
            }
        });
    }

    /// Opens it, or closes it while open.
    fn fold(self) {
        self.open.update(|open| *open = !*open);
    }

    /// Begins a reply, holding at first what it quotes, if anything; the thread opens for it.
    fn begin_reply(self, quoting: Vec<CommentBlock>) {
        self.quoting.set(quoting);
        self.open.set(true);
        self.writing.set(true);
    }

    /// Stops writing a reply, what was written left unsent.
    fn stop_writing(self) {
        self.writing.set(false);
    }

    /// Opens a reply of yours to be changed.
    fn change(self, reply: FeedbackId) {
        self.changing.set(Some(reply));
    }

    fn being_changed(self, reply: &FeedbackId) -> bool {
        self.changing
            .with(|changing| changing.as_ref() == Some(reply))
    }

    /// Stops changing a reply, what was written left unsaved.
    fn stop_changing(self) {
        self.changing.set(None);
    }

    /// A reply sent: it joins the others, and writing stops.
    fn sent(self, reply: Reply) {
        self.failed.clear();
        self.replies.update(|replies| replies.push(reply));
        self.recounted();
        self.writing.set(false);
    }

    /// A reply of yours changed: it takes the old one's place, and changing it stops.
    fn rewritten(self, rewritten: Reply) {
        self.failed.clear();
        self.replies.update(|replies| {
            if let Some(held) = replies.iter_mut().find(|reply| reply.id == rewritten.id) {
                *held = rewritten;
            }
        });
        self.changing.set(None);
    }

    fn deleted(self, reply: &FeedbackId) {
        self.replies
            .update(|replies| replies.retain(|held| held.id != *reply));
        self.recounted();
    }

    /// What was asked failed; it shows in the thread until a reply is sent or changed.
    fn refused(self, failure: ApiError) {
        self.failed.tell(failure);
    }
}

/// Who reads a thread from outside the project, as far as the one replying should know it:
/// whether it hangs off a remark, every reader's to see, the guest whose comment it is, if any,
/// and whether whoever replies is a guest themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadByGuests {
    pub on_a_remark: bool,
    pub guest_who_gave_it: Option<String>,
    pub replying_as_a_guest: bool,
}

impl ReadByGuests {
    /// The thread of a piece, as a member or, where so, a guest replies there.
    pub fn of(piece: &Feedback, replying_as_a_guest: bool) -> Self {
        Self {
            on_a_remark: piece.kind == FeedbackKind::Remark,
            guest_who_gave_it: (piece.by_a_guest && !piece.by_you)
                .then(|| piece.written_by.clone())
                .flatten(),
            replying_as_a_guest,
        }
    }

    /// What the reply field says of who reads the reply, where a guest does, and only then:
    /// in the thread of a guest's comment, that the guest reads it; in a remark's thread,
    /// once a guest replied there, that guests see a reply only where it names them;
    /// and to a guest replying to a remark, that only they and the authors see it.
    fn said(&self, a_guest_replied: bool) -> Option<String> {
        match (self.replying_as_a_guest, &self.guest_who_gave_it) {
            (true, _) => self
                .on_a_remark
                .then(|| speech::say("feedback-reply-seen-by-authors")),
            (false, Some(guest)) => Some(speech::say_about(
                "feedback-reply-read-by-the-guest",
                "guest",
                guest,
            )),
            (false, None) => (self.on_a_remark && a_guest_replied)
                .then(|| speech::say("feedback-reply-reaches-guests-named")),
        }
    }
}

/// The replies on a piece given, under it: how many there are, opened to read them, and a reply written there.
/// A reply is sent at once; yours may be changed, and deleted once asked. What others reply is taken in as it is heard.
/// Where a guest reads the reply, the field says so.
pub fn thread(root: FeedbackId, counted: u32, read_by: ReadByGuests) -> impl IntoView {
    ShownThread::under(expect_context::<Threads>().of(root, counted), read_by).view()
}

/// The replies on a piece given, open from the start, as where the piece is shown on its own;
/// the reply asked for, if any, brought into sight and pointed out once it is drawn.
pub fn thread_opened(
    root: FeedbackId,
    counted: u32,
    pointed_out: Option<FeedbackId>,
    read_by: ReadByGuests,
) -> impl IntoView {
    let thread = expect_context::<Threads>().of(root, counted);
    thread.open.set(true);
    thread.pointed_out.set(pointed_out);

    ShownThread::under(thread, read_by).view()
}

/// A thread as it is shown under its piece, for as long as it is: who reads a reply there, and the reply being sent.
/// Built under the piece, it asks for the replies once opened, or once a reply to a remark is begun,
/// so the field knows whether a guest replied, and takes in what is heard on it.
#[derive(Clone, Copy)]
struct ShownThread {
    thread: Thread,
    read_by: StoredValue<ReadByGuests>,
    sending: Action<Vec<CommentBlock>, ()>,
}

impl ShownThread {
    fn under(thread: Thread, read_by: ReadByGuests) -> Self {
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

    fn view(self) -> impl IntoView {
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
    fn folding(self) -> Option<impl IntoView + use<>> {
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
    fn replying(self) -> Option<impl IntoView + use<>> {
        (!self.thread.writing.get())
            .then(|| replying(self.thread, Vec::new(), "feedback-reply-to-comment"))
    }

    fn replies(self) -> impl IntoView {
        let thread = self.thread;

        For(ForProps::builder()
            .each(move || thread.replies.get())
            .key(Clone::clone)
            .children(move |reply| ShownReply::of(reply, thread).view())
            .build())
    }

    /// The reply being written, beginning as begun, and above its button who reads it, where a guest does.
    fn reply_written(self) -> impl IntoView {
        let (thread, sending, read_by) = (self.thread, self.sending, self.read_by);

        html::div().class("reply").child(composer::composer(
            thread.quoting.get(),
            FeedbackKind::Comment,
            "feedback-send-reply",
            sending.pending().into(),
            move |comment| _ = sending.dispatch(comment),
            move || thread.stop_writing(),
            move || {
                let a_guest_replied = thread
                    .replies
                    .with(|replies| replies.iter().any(|reply| reply.by_a_guest));

                read_by
                    .with_value(|read_by| read_by.said(a_guest_replied))
                    .map(|said| html::p().class("read-by").child(said))
            },
        ))
    }
}

/// What begins a reply: on the comment itself, or on a reply, quoting it, as the thread is flat.
fn replying(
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
fn quoted(reply: &Reply) -> Vec<CommentBlock> {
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
                    CommentRun::Mention { name, .. } => column::mentioned(name.as_deref()),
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
            run(column::named(reply.by_you, reply.written_by.as_ref()), true),
            run(": ".to_owned(), false),
            run(column::shortened(said.trim()), false),
        ]),
        CommentBlock::Paragraph(Vec::new()),
    ]
}

fn replies_counted(counted: u32) -> String {
    let mut args = FluentArgs::new();
    args.set("count", counted);

    speech::say_with("feedback-replies", &args)
}

/// A reply in its thread, with who sent it and when; yours may be changed, and deleted once asked.
#[derive(Clone, Copy)]
struct ShownReply {
    reply: StoredValue<Reply>,
    thread: Thread,
    deleting: Action<(), ()>,
    rewriting: Action<Vec<CommentBlock>, ()>,
}

impl ShownReply {
    fn of(reply: Reply, thread: Thread) -> Self {
        let reply = StoredValue::new(reply);
        let id = move || reply.with_value(|reply| reply.id.clone());

        Self {
            reply,
            thread,
            deleting: Action::new_local(move |_: &()| {
                let id = id();

                async move {
                    match service::delete(&id).await {
                        Ok(()) => thread.deleted(&id),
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

    fn id(self) -> FeedbackId {
        self.reply.with_value(|reply| reply.id.clone())
    }

    fn view(self) -> impl IntoView {
        let being_changed = Memo::new(move |_| self.thread.being_changed(&self.id()));
        let drawn = NodeRef::<html::Article>::new();
        self.point_out_once_drawn(drawn);

        self.reply.with_value(|reply| {
            html::article()
                .node_ref(drawn)
                .class("reply")
                .attr("data-feedback", reply.id.to_string())
                .child((
                    column::who_wrote(
                        (!reply.erased)
                            .then(|| column::named(reply.by_you, reply.written_by.as_ref())),
                        column::Marked {
                            a_guest: reply.by_a_guest && !reply.by_you,
                            a_remark: false,
                        },
                        reply.written_at,
                        reply.edited,
                        None,
                    ),
                    move || match being_changed.get() {
                        true => self.rewritten().into_any(),
                        false => self.shown().into_any(),
                    },
                ))
        })
    }

    /// Brings it into sight and makes it pulse once drawn, where its thread was opened at it.
    fn point_out_once_drawn(self, drawn: NodeRef<html::Article>) {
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
    fn rewritten(self) -> impl IntoView {
        let (thread, rewriting) = (self.thread, self.rewriting);

        composer::composer(
            self.reply.with_value(|reply| reply.comment.clone()),
            FeedbackKind::Comment,
            "feedback-save-reply",
            rewriting.pending().into(),
            move |comment| _ = rewriting.dispatch(comment),
            move || thread.stop_changing(),
            (),
        )
    }

    /// What it says, and under it replying to it and, on yours, changing and deleting it.
    fn shown(self) -> impl IntoView {
        let (erased, yours) = self.reply.with_value(|reply| (reply.erased, reply.by_you));

        (
            self.reply
                .with_value(|reply| column::said(&reply.comment, reply.erased)),
            html::div().class("note-actions").child((
                (!erased).then(|| {
                    replying(
                        self.thread,
                        self.reply.with_value(quoted),
                        "feedback-reply-to-reply",
                    )
                }),
                yours.then(|| self.your_actions()),
            )),
        )
    }

    fn your_actions(self) -> impl IntoView {
        (
            html::button()
                .r#type("button")
                .attr("aria-label", speech::said("feedback-change-reply"))
                .on(ev::click, move |_| self.thread.change(self.id()))
                .child(speech::said("feedback-change")),
            column::deleting_given(
                &speech::say("feedback-delete-reply-asked"),
                "feedback-delete-reply",
                self.deleting,
            ),
        )
    }
}

/// The replies heard to have changed, as found: those found take their new form or join the thread,
/// and those changed but not found any more are let go of.
fn taken_in(replies: &mut Vec<Reply>, changed: &[FeedbackId], found: Vec<Reply>) {
    replies
        .retain(|reply| !changed.contains(&reply.id) || found.iter().any(|one| one.id == reply.id));
    for reply in found {
        match replies.iter_mut().find(|one| one.id == reply.id) {
            Some(held) => *held = reply,
            None => replies.push(reply),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;

    fn a_reply(id: &str, edited: bool) -> Reply {
        Reply {
            id: FeedbackId::from(id.to_owned()),
            root: FeedbackId::from("root".to_owned()),
            comment: Vec::new(),
            by_you: false,
            written_by: None,
            by_a_guest: false,
            written_at: OffsetDateTime::UNIX_EPOCH,
            edited,
            erased: false,
        }
    }

    fn named(replies: &[Reply]) -> Vec<String> {
        replies.iter().map(|reply| reply.id.to_string()).collect()
    }

    fn ids(names: &[&str]) -> Vec<FeedbackId> {
        names
            .iter()
            .map(|name| FeedbackId::from((*name).to_owned()))
            .collect()
    }

    #[test]
    fn replies_changed_take_their_new_form_and_new_ones_join_the_thread() {
        // given: two replies held
        let mut replies = vec![a_reply("first", false), a_reply("second", false)];

        // when: the first changed and a third came, both found
        taken_in(
            &mut replies,
            &ids(&["first", "third"]),
            vec![a_reply("first", true), a_reply("third", false)],
        );

        // then: the first took its new form where it stood, and the third joined at the end
        assert_eq!(named(&replies), ["first", "second", "third"]);
        assert!(replies[0].edited);
    }

    #[test]
    fn a_reply_changed_but_not_found_any_more_is_let_go_of() {
        // given: two replies held
        let mut replies = vec![a_reply("first", false), a_reply("second", false)];

        // when: the second changed, but nothing was found of it
        taken_in(&mut replies, &ids(&["second"]), Vec::new());

        // then: only the first is left
        assert_eq!(named(&replies), ["first"]);
    }

    #[test]
    fn a_guest_reads_a_reply_to_their_own_comment() {
        // given: the thread of a guest's comment, a member replying
        let read_by = ReadByGuests {
            guest_who_gave_it: Some("Ada".to_owned()),
            ..ReadByGuests::default()
        };

        // expect: the field says so, whether or not a guest replied
        assert!(read_by.said(false).is_some());
    }

    #[test]
    fn nothing_is_said_where_no_guest_reads_the_reply() {
        // given: a member replying to a member's comment, and to a remark no guest replied to
        let on_a_comment = ReadByGuests::default();
        let on_a_remark = ReadByGuests {
            on_a_remark: true,
            ..ReadByGuests::default()
        };

        // expect: nothing is said of who reads it
        assert_eq!(on_a_comment.said(true), None);
        assert_eq!(on_a_remark.said(false), None);
    }
}
