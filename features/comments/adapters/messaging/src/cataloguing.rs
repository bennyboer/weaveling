use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use comments_contract::{
    CommentEventDTO, DELETED, DRAFTED, ERASED, MARKED_DONE, MARKED_NOT_DONE, RESTORED, REWORDED,
    SUBMITTED, TRASHED, VISIBILITY_CHANGED,
};
use comments_core::{Catalogued, CommentId, CommentsCore};
use inbox::KeptHandler;
use messaging::{Failure, Handler, Message, WithoutInbox};
use outbox::{Origin, Outbox};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use transactions::Transaction;

/// The kind of the pieces whose follow-ups are asked for.
pub(crate) const COMMENT_KIND: &str = "comment";

/// What a piece catalogued is still to have done, under its routing key: erased as it is about something gone,
/// or settled as its writer who is gone asked. A piece kept asks for nothing.
pub(crate) fn follow_up_of(catalogued: Catalogued, piece: &str) -> Option<(&'static str, Value)> {
    let comments = piece.to_owned();
    let (routing, asked) = match catalogued {
        Catalogued::Kept => return None,
        Catalogued::Orphaned => (
            ERASE_ORPHANED_COMMENTS,
            serde_json::to_value(EraseOrphanedCommentsDTO { comment: comments }),
        ),
        Catalogued::LeftByWriterGone => (
            SETTLE_LEFT_BY_WRITER_GONE,
            serde_json::to_value(SettleLeftByWriterGoneDTO { comment: comments }),
        ),
    };

    Some((routing, asked.expect("a follow-up is plain data")))
}

pub const ERASE_ORPHANED_COMMENTS: &str = "follow-up.comments.erase-orphaned";

/// A piece heard of only once what it is about was gone, still to be erased.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct EraseOrphanedCommentsDTO {
    pub comment: String,
}

pub const SETTLE_LEFT_BY_WRITER_GONE: &str = "follow-up.comments.settle-left-by-writer-gone";

/// A piece heard of only once its writer was gone, still to be settled as they asked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SettleLeftByWriterGoneDTO {
    pub comment: String,
}

/// Keeps each comment in the catalog as its events leave it, read back from them,
/// apart from the transaction it changed in; whoever follows its project live is told from here.
/// A piece found about something gone, a deleted copy or a deleted comment, is not kept but asked to be erased,
/// as the sweep that went before could not find it. A piece found written by a writer who is gone
/// is asked to be settled as they asked, for the same reason.
pub struct CatalogueCommentsListener {
    comments: CommentsCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl CatalogueCommentsListener {
    pub fn new(comments: CommentsCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            comments,
            outbox,
            clock,
        }
    }
}

#[async_trait]
impl KeptHandler for CatalogueCommentsListener {
    const NAME: &'static str = "catalogue-comments";
    const LISTENS_TO: &'static [&'static str] = &[
        DRAFTED,
        REWORDED,
        SUBMITTED,
        VISIBILITY_CHANGED,
        MARKED_DONE,
        MARKED_NOT_DONE,
        TRASHED,
        RESTORED,
        DELETED,
        ERASED,
    ];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<CommentEventDTO>(message)?;
        let piece =
            CommentId::from_str(&told.aggregate.id).map_err(|_| "the message names no comment")?;

        let catalogued = self.comments.catalogue(Some(transaction), &piece).await?;
        let named = piece.to_string();
        if let Some((routing, asked)) = crate::cataloguing::follow_up_of(catalogued, &named) {
            self.outbox
                .enqueue_follow_up_within(
                    transaction,
                    Origin {
                        aggregate: named.as_str(),
                        kind: COMMENT_KIND,
                        version: Some(told.aggregate.version),
                    },
                    message,
                    routing,
                    &asked,
                    self.clock.now(),
                )
                .await?;
        }

        Ok(())
    }
}

/// Erases a piece found about something gone, words and all.
pub struct EraseOrphanedCommentsListener {
    comments: CommentsCore,
}

impl EraseOrphanedCommentsListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait]
impl Handler for EraseOrphanedCommentsListener {
    const NAME: &'static str = "comments-erase-orphaned";
    const LISTENS_TO: &'static [&'static str] = &[ERASE_ORPHANED_COMMENTS];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: EraseOrphanedCommentsDTO = message.payload_as()?;
        let piece =
            CommentId::from_str(&asked.comment).map_err(|_| "the follow-up names no comment")?;

        Ok(self.comments.erase_orphan(&piece).await?)
    }
}

/// Settles a piece found written by a writer who is gone, as they asked:
/// a draft dropped, a submission erased, or a guest's collapsed so it keeps no name.
pub struct SettleLeftByWriterGoneListener {
    comments: CommentsCore,
}

impl SettleLeftByWriterGoneListener {
    pub fn new(comments: CommentsCore) -> Self {
        Self { comments }
    }
}

#[async_trait]
impl Handler for SettleLeftByWriterGoneListener {
    const NAME: &'static str = "comments-settle-left-by-writer-gone";
    const LISTENS_TO: &'static [&'static str] = &[SETTLE_LEFT_BY_WRITER_GONE];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: SettleLeftByWriterGoneDTO = message.payload_as()?;
        let piece =
            CommentId::from_str(&asked.comment).map_err(|_| "the follow-up names no comment")?;

        Ok(self.comments.settle_left_by_writer_gone(&piece).await?)
    }
}
