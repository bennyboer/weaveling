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
use transacting::Transaction;

pub const ERASE_ORPHANED_FEEDBACK: &str = "follow-up.feedback.erase-orphaned";

/// A piece heard of only once what it is about was gone, still to be erased.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct EraseOrphanedFeedbackDTO {
    pub feedback: String,
}

/// Keeps each piece of feedback in the catalog as its events leave it, read back from them,
/// apart from the transaction it changed in; whoever follows its project live is told from here.
/// A piece found about something gone, a deleted copy or a deleted comment, is not kept but asked to be erased,
/// as the sweep that went before could not find it.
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
    const WHEN_REFUSED: &'static str = "A piece of feedback was written, changed, deleted or erased, but the lists of feedback do not show it.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<FeedbackEventDTO>(message)?;
        let piece = FeedbackId::from_str(&told.aggregate.id)
            .map_err(|_| "the message names no piece of feedback")?;

        if self.feedback.catalogue(Some(transaction), &piece).await? == Catalogued::Orphaned {
            let named = piece.to_string();
            self.outbox
                .enqueue_follow_up_within(
                    transaction,
                    Origin {
                        aggregate: named.as_str(),
                        kind: "feedback",
                        version: Some(told.aggregate.version),
                    },
                    message,
                    ERASE_ORPHANED_FEEDBACK,
                    &EraseOrphanedFeedbackDTO {
                        feedback: named.clone(),
                    },
                    self.clock.now(),
                )
                .await?;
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
    const WHEN_REFUSED: &'static str = "A piece of feedback about a deleted copy or comment was not erased. Its words stay stored, though nobody can find it any more.";
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: EraseOrphanedFeedbackDTO = message.payload_as()?;
        let piece = FeedbackId::from_str(&asked.feedback)
            .map_err(|_| "the follow-up names no piece of feedback")?;

        Ok(self.feedback.erase_orphan(&piece).await?)
    }
}
