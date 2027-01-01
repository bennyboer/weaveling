/// A thread as it is held: its replies, what is being written in it, and what is heard about it.
mod held;
/// A thread as it is shown under its piece, folded or open, with what replies to it.
mod shown;
/// One reply in a thread, as it is shown.
mod shown_reply;

use std::collections::HashMap;

use leptos::IntoView;
use leptos::prelude::*;

use crate::comments::model::{Comment, CommentId, Visibility};
use crate::comments::thread::held::Thread;
use crate::comments::thread::shown::ShownThread;
use crate::comments::trashing::Trashing;
use crate::speech;

/// The threads shown in one place, the column, the comments view or an inspector, each kept by the piece it is on.
/// So a thread stays as it was, open and with its replies, while the note it is under is drawn again as its piece changes.
#[derive(Clone, Copy)]
pub struct Threads {
    kept: StoredValue<HashMap<CommentId, Thread>>,
    owner: StoredValue<Owner>,
    trashing: StoredValue<Option<Trashing>>,
}

impl Threads {
    /// Threads kept for as long as the place they are shown in; a reply deleted in them goes into the trash
    /// where trashing is given, as for a member, and is gone for good where it is not, as for a guest.
    pub(crate) fn here(trashing: Option<Trashing>) -> Self {
        Self {
            kept: StoredValue::new(HashMap::new()),
            owner: StoredValue::new(
                Owner::current().expect("threads are kept where something is shown"),
            ),
            trashing: StoredValue::new(trashing),
        }
    }

    /// Opens the thread on a piece, a reply in it pointed out once it is drawn, as a link to the reply asks.
    pub fn opened_at(self, root: CommentId, counted: u32, reply: CommentId) {
        let thread = self.of(root, counted);
        thread.open.set(true);
        thread.pointed_out.set(Some(reply));
    }

    /// The thread on a piece, as it was if it was shown before; until its replies are asked for,
    /// it takes the count the piece was listed with.
    fn of(self, root: CommentId, counted: u32) -> Thread {
        if let Some(thread) = self.kept.with_value(|kept| kept.get(&root).copied()) {
            if !thread.asked.get_untracked() {
                thread.counted.set(counted);
            }
            return thread;
        }
        let thread = self
            .owner
            .get_value()
            .with(|| Thread::on(root.clone(), counted, self.trashing.get_value()));
        self.kept.update_value(|kept| {
            kept.insert(root, thread);
        });

        thread
    }
}

/// Who reads a thread from outside the project, as far as the one replying should know it:
/// whether it hangs off a comment for the readers, every reader's to see, the guest whose comment it is, if any,
/// and whether whoever replies is a guest themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadByGuests {
    pub for_the_readers: bool,
    pub guest_who_gave_it: Option<String>,
    pub replying_as_a_guest: bool,
}

impl ReadByGuests {
    /// The thread of a piece, as a member or, where so, a guest replies there.
    pub fn of(piece: &Comment, replying_as_a_guest: bool) -> Self {
        Self {
            for_the_readers: piece.visibility == Visibility::Readers,
            guest_who_gave_it: (piece.by_a_guest && !piece.by_you)
                .then(|| piece.written_by.clone())
                .flatten(),
            replying_as_a_guest,
        }
    }

    /// What the reply field says of who reads the reply, where a guest does, and only then:
    /// in the thread of a guest's comment, that the guest reads it; in the thread of a comment for the readers,
    /// once a guest replied there, that guests see a reply only where it names them;
    /// and to a guest replying to a comment for the readers, that only they and the authors see it.
    fn said(&self, a_guest_replied: bool) -> Option<String> {
        match (self.replying_as_a_guest, &self.guest_who_gave_it) {
            (true, _) => self
                .for_the_readers
                .then(|| speech::say("comments-reply-seen-by-authors")),
            (false, Some(guest)) => Some(speech::say_with(
                "comments-reply-read-by-the-guest",
                &[("guest", guest.as_str().into())],
            )),
            (false, None) => (self.for_the_readers && a_guest_replied)
                .then(|| speech::say("comments-reply-reaches-guests-named")),
        }
    }
}

/// The replies on a piece given, under it: how many there are, opened to read them, and a reply written there.
/// A reply is sent at once; yours may be changed, and deleted once asked. What others reply is taken in as it is heard.
/// Where a guest reads the reply, the field says so.
pub fn thread(root: CommentId, counted: u32, read_by: ReadByGuests) -> impl IntoView {
    ShownThread::under(expect_context::<Threads>().of(root, counted), read_by).view()
}

/// The replies on a piece given, open from the start, as where the piece is shown on its own;
/// the reply asked for, if any, brought into sight and pointed out once it is drawn.
pub fn thread_opened(
    root: CommentId,
    counted: u32,
    pointed_out: Option<CommentId>,
    read_by: ReadByGuests,
) -> impl IntoView {
    let thread = expect_context::<Threads>().of(root, counted);
    thread.open.set(true);
    thread.pointed_out.set(pointed_out);

    ShownThread::under(thread, read_by).view()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // given: a member replying to a member's comment, and to a comment for the readers no guest replied to
        let on_a_comment = ReadByGuests::default();
        let for_the_readers = ReadByGuests {
            for_the_readers: true,
            ..ReadByGuests::default()
        };

        // expect: nothing is said of who reads it
        assert_eq!(on_a_comment.said(true), None);
        assert_eq!(for_the_readers.said(false), None);
    }
}
