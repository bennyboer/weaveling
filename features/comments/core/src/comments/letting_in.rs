use async_trait::async_trait;
use eventsourcing::Agent;
use guests_support::{HearsGuestAccess, Subject};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::comments::CommentsCore;
use crate::error::CommentsError;
use crate::link::ReadingCopyLink;

/// The kind a reading copy is told by, as a subject guests are let in to.
const READING_COPY: &str = "reading_copy";

/// A reading copy, as a subject guests are let in to.
pub(crate) fn as_subject(copy: &ReadingCopyLink) -> Subject {
    Subject::new(READING_COPY, copy.as_str())
}

#[async_trait]
impl HearsGuestAccess for CommentsCore {
    type Refused = CommentsError;

    /// Lets a guest give comments on the reading copy they joined, with or without an account, as the guests tell it.
    /// A copy deleted lets nobody in, as its tombstone keeps a late guest out;
    /// a subject of another kind takes no comments here, and is passed by.
    async fn let_guest_in(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), CommentsError> {
        if subject.kind != READING_COPY {
            return Ok(());
        }

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .let_in(transaction, guest, subject, version, told_at)
                .await?;

            Ok(())
        })
    }

    /// Shuts a guest out of what they joined, as the guests tell it; a subject other than a reading copy is passed by,
    /// as nobody is let in to one here. An account shut out watches the threads in the copy no more,
    /// unless a newer word let it back in, so a shut-out heard late ends nothing.
    async fn shut_guest_out(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), CommentsError> {
        if subject.kind != READING_COPY {
            return Ok(());
        }

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .shut_out(transaction, guest, subject, version, told_at)
                .await?;
            if self
                .guest_access
                .lets_in(Some(&mut *transaction), guest, subject)
                .await?
            {
                return Ok(());
            }

            self.stop_watching_as_guest(transaction, guest, subject)
                .await
        })
    }

    /// Forgets a guest on the reading copy they joined, as the guests forgot them; a subject of another kind
    /// is passed by, as nobody is let in to one here. An account forgotten watches the threads in the copy no more.
    async fn forget_guest(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CommentsError> {
        if subject.kind != READING_COPY {
            return Ok(());
        }

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .forget_guest(transaction, guest, subject, at)
                .await?;
            self.stop_watching_as_guest(transaction, guest, subject)
                .await
        })
    }
}

impl CommentsCore {
    /// Ends the watches an account held as a guest on the threads in a reading copy it is let in to no more;
    /// a guest without an account watches nothing.
    async fn stop_watching_as_guest(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
    ) -> Result<(), CommentsError> {
        let Agent::Account(account) = guest else {
            return Ok(());
        };

        self.stop_watching_threads_in(
            transaction,
            account,
            &ReadingCopyLink::from(subject.id.as_str()),
        )
        .await
    }
}
