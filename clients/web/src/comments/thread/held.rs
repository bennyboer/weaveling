use comments_contract::SubjectDTO;
use leptos::prelude::*;

use crate::comments::followed::Heard;
use crate::comments::model::{CommentBlock, CommentId, Reply};
use crate::comments::service;
use crate::comments::trashing::Trashing;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;

/// A thread under a piece given, its root, and what is going on in it:
/// its replies once asked for, how many there are, whether it is open, and which of yours is being changed.
#[derive(Clone, Copy)]
pub(super) struct Thread {
    pub(super) root: StoredValue<CommentId>,
    /// How a reply deleted in it goes into the project's trash; none where it is gone for good, as for a guest.
    trashing: StoredValue<Option<Trashing>>,
    /// Whether its replies were asked for, so it holds them all and takes in what changes.
    pub(super) asked: RwSignal<bool>,
    pub(super) replies: RwSignal<Vec<Reply>>,
    pub(super) counted: RwSignal<u32>,
    pub(super) open: RwSignal<bool>,
    pub(super) writing: RwSignal<bool>,
    /// What a reply being begun holds at first: nothing, or the reply it answers, quoted.
    pub(super) quoting: RwSignal<Vec<CommentBlock>>,
    pub(super) changing: RwSignal<Option<CommentId>>,
    pub(super) failed: Refused,
    /// The reply to bring into sight and point out once it is drawn, as its own page asks.
    pub(super) pointed_out: RwSignal<Option<CommentId>>,
}

impl Thread {
    pub(super) fn on(root: CommentId, counted: u32, trashing: Option<Trashing>) -> Self {
        Self {
            trashing: StoredValue::new(trashing),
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
    pub(super) fn asked_anew(self) {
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
    pub(super) fn recounted(self) {
        let held = self.replies.with_untracked(Vec::len);
        _ = self
            .counted
            .try_set(u32::try_from(held).unwrap_or(u32::MAX));
    }

    /// Takes in what was heard on it: once its replies were asked for, those changed are asked for again
    /// and those gone let go of, or all of them again after a break; until then only its count is asked for.
    pub(super) fn heard(self, heard: &Heard) {
        let on_it = SubjectDTO::Comment(self.root.get_value().to_string()).to_string();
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
                    crate::comments::thread::held::taken_in(replies, &changed, found);
                });
                self.recounted();
            }
        });
    }

    /// Opens it, or closes it while open.
    pub(super) fn fold(self) {
        self.open.update(|open| *open = !*open);
    }

    /// Begins a reply, holding at first what it quotes, if anything; the thread opens for it.
    pub(super) fn begin_reply(self, quoting: Vec<CommentBlock>) {
        self.quoting.set(quoting);
        self.open.set(true);
        self.writing.set(true);
    }

    /// Stops writing a reply, what was written left unsent.
    pub(super) fn stop_writing(self) {
        self.writing.set(false);
    }

    /// Opens a reply of yours to be changed.
    pub(super) fn change(self, reply: CommentId) {
        self.changing.set(Some(reply));
    }

    pub(super) fn being_changed(self, reply: &CommentId) -> bool {
        self.changing
            .with(|changing| changing.as_ref() == Some(reply))
    }

    /// Stops changing a reply, what was written left unsaved.
    pub(super) fn stop_changing(self) {
        self.changing.set(None);
    }

    /// A reply sent: it joins the others, and writing stops.
    pub(super) fn sent(self, reply: Reply) {
        self.failed.clear();
        self.replies.update(|replies| replies.push(reply));
        self.recounted();
        self.writing.set(false);
    }

    /// A reply of yours changed: it takes the old one's place, and changing it stops.
    pub(super) fn rewritten(self, rewritten: Reply) {
        self.failed.clear();
        self.replies.update(|replies| {
            if let Some(held) = replies.iter_mut().find(|reply| reply.id == rewritten.id) {
                *held = rewritten;
            }
        });
        self.changing.set(None);
    }

    pub(super) fn deleted(self, reply: &CommentId) {
        self.replies
            .update(|replies| replies.retain(|held| held.id != *reply));
        self.recounted();
    }

    /// Whether a reply deleted in it goes into the project's trash, rather than being gone for good.
    pub(super) fn trashes(self) -> bool {
        self.trashing.with_value(Option::is_some)
    }

    /// A reply went into the trash: it leaves, and a toast tells it, whose Undo brings it back where it was.
    pub(super) fn trashed(self, reply: Reply) {
        self.deleted(&reply.id);
        self.trashing.with_value(|trashing| {
            if let Some(trashing) = trashing {
                let id = reply.id.clone();
                trashing.tell("comments-reply-trashed", &id, move || {
                    self.brought_back(reply.clone())
                });
            }
        });
    }

    /// A reply taken out of the trash again takes its place in the thread, in the order sent.
    fn brought_back(self, reply: Reply) {
        self.replies.update(|replies| {
            if !replies.iter().any(|held| held.id == reply.id) {
                replies.push(reply);
                replies.sort_by_key(|held| held.written_at);
            }
        });
        self.recounted();
    }

    /// What was asked failed; it shows in the thread until a reply is sent or changed.
    pub(super) fn refused(self, failure: ApiError) {
        self.failed.tell(failure);
    }
}

/// The replies heard to have changed, as found: those found take their new form or join the thread,
/// and those changed but not found any more are let go of.
pub(super) fn taken_in(replies: &mut Vec<Reply>, changed: &[CommentId], found: Vec<Reply>) {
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
            id: CommentId::from(id.to_owned()),
            root: CommentId::from("root".to_owned()),
            text: Vec::new(),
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

    fn ids(names: &[&str]) -> Vec<CommentId> {
        names
            .iter()
            .map(|name| CommentId::from((*name).to_owned()))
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
}
