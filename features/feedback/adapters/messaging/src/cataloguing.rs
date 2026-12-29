use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use feedback_contract::{
    DELETED, DRAFTED, ERASED, FeedbackEventDTO, MARKED_DONE, MARKED_NOT_DONE, REWORDED, SUBMITTED,
};
use feedback_core::{Catalogued, FeedbackCore, FeedbackId};
use inbox::KeptHandler;
use messaging::{Failure, Handler, Message, WithoutInbox};
use outbox::{Origin, Outbox};
use serde::{Deserialize, Serialize};
use transactions::Transaction;

pub const ERASE_ORPHANED_FEEDBACK: &str = "follow-up.feedback.erase-orphaned";

/// A piece heard of only once what it is about was gone, still to be erased.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct EraseOrphanedFeedbackDTO {
    pub feedback: String,
}

pub const SETTLE_LEFT_BY_WRITER_GONE: &str = "follow-up.feedback.settle-left-by-writer-gone";

/// A piece heard of only once its writer was gone, still to be settled as they asked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SettleLeftByWriterGoneDTO {
    pub feedback: String,
}

/// Keeps each piece of feedback in the catalog as its events leave it, read back from them,
/// apart from the transaction it changed in; whoever follows its project live is told from here.
/// A piece found about something gone, a deleted copy or a deleted comment, is not kept but asked to be erased,
/// as the sweep that went before could not find it. A piece found written by a writer who is gone
/// is asked to be settled as they asked, for the same reason.
pub struct CatalogueFeedbackListener {
    feedback: FeedbackCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl CatalogueFeedbackListener {
    pub fn new(feedback: FeedbackCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            feedback,
            outbox,
            clock,
        }
    }
}

#[async_trait]
impl KeptHandler for CatalogueFeedbackListener {
    const NAME: &'static str = "catalogue-feedback";
    const LISTENS_TO: &'static [&'static str] = &[
        DRAFTED,
        REWORDED,
        SUBMITTED,
        MARKED_DONE,
        MARKED_NOT_DONE,
        DELETED,
        ERASED,
    ];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<FeedbackEventDTO>(message)?;
        let piece = FeedbackId::from_str(&told.aggregate.id)
            .map_err(|_| "the message names no piece of feedback")?;

        let catalogued = self.feedback.catalogue(Some(transaction), &piece).await?;
        let named = piece.to_string();
        let origin = Origin {
            aggregate: named.as_str(),
            kind: "feedback",
            version: Some(told.aggregate.version),
        };
        match catalogued {
            Catalogued::Kept => {}
            Catalogued::Orphaned => {
                self.outbox
                    .enqueue_follow_up_within(
                        transaction,
                        origin,
                        message,
                        ERASE_ORPHANED_FEEDBACK,
                        &EraseOrphanedFeedbackDTO {
                            feedback: named.clone(),
                        },
                        self.clock.now(),
                    )
                    .await?;
            }
            Catalogued::LeftByWriterGone => {
                self.outbox
                    .enqueue_follow_up_within(
                        transaction,
                        origin,
                        message,
                        SETTLE_LEFT_BY_WRITER_GONE,
                        &SettleLeftByWriterGoneDTO {
                            feedback: named.clone(),
                        },
                        self.clock.now(),
                    )
                    .await?;
            }
        }

        Ok(())
    }
}

/// Erases a piece found about something gone, words and all.
pub struct EraseOrphanedFeedbackListener {
    feedback: FeedbackCore,
}

impl EraseOrphanedFeedbackListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl Handler for EraseOrphanedFeedbackListener {
    const NAME: &'static str = "feedback-erase-orphaned";
    const LISTENS_TO: &'static [&'static str] = &[ERASE_ORPHANED_FEEDBACK];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: EraseOrphanedFeedbackDTO = message.payload_as()?;
        let piece = FeedbackId::from_str(&asked.feedback)
            .map_err(|_| "the follow-up names no piece of feedback")?;

        Ok(self.feedback.erase_orphan(&piece).await?)
    }
}

/// Settles a piece found written by a writer who is gone, as they asked:
/// a draft dropped, a submission erased, or a guest's collapsed so it keeps no name.
pub struct SettleLeftByWriterGoneListener {
    feedback: FeedbackCore,
}

impl SettleLeftByWriterGoneListener {
    pub fn new(feedback: FeedbackCore) -> Self {
        Self { feedback }
    }
}

#[async_trait]
impl Handler for SettleLeftByWriterGoneListener {
    const NAME: &'static str = "feedback-settle-left-by-writer-gone";
    const LISTENS_TO: &'static [&'static str] = &[SETTLE_LEFT_BY_WRITER_GONE];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: SettleLeftByWriterGoneDTO = message.payload_as()?;
        let piece = FeedbackId::from_str(&asked.feedback)
            .map_err(|_| "the follow-up names no piece of feedback")?;

        Ok(self.feedback.settle_left_by_writer_gone(&piece).await?)
    }
}
