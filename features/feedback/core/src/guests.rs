use async_trait::async_trait;
use eventsourcing::Agent;
use guest_access::{HearsGuestAccess, Subject};
use transacting::Transaction;

use crate::error::FeedbackError;
use crate::feedback::FeedbackCore;
use crate::link::ReadingCopyLink;

/// The kind a reading copy is told by, as a subject guests are let in to.
const READING_COPY: &str = "reading_copy";

/// A reading copy, as a subject guests are let in to.
pub(crate) fn as_subject(copy: &ReadingCopyLink) -> Subject {
    Subject::new(READING_COPY, copy.as_str())
}

#[async_trait]
impl HearsGuestAccess for FeedbackCore {
    type Refused = FeedbackError;

    /// Lets a guest give feedback on the reading copy they joined, with or without an account, as the guests tell it.
    /// A copy deleted lets nobody in, as its tombstone keeps a late guest out;
    /// a subject of another kind takes no feedback here, and is passed by.
    async fn let_guest_in(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
    ) -> Result<(), FeedbackError> {
        if subject.kind != READING_COPY {
            return Ok(());
        }

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .let_in(transaction, guest, subject)
                .await?;

            Ok(())
        })
    }
}
