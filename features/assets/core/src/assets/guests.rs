use async_trait::async_trait;
use eventsourcing::Agent;
use guests_support::{HearsGuestAccess, Subject};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::assets::AssetsCore;
use crate::error::AssetsError;
use crate::uses::ReadingCopyLink;

/// The kind a reading copy is told by, as a subject guests are let in to.
const READING_COPY: &str = "reading_copy";

/// A reading copy, as a subject guests are let in to.
pub(crate) fn as_subject(copy: &ReadingCopyLink) -> Subject {
    Subject::new(READING_COPY, copy.as_str())
}

/// The reading copy a subject is, if it is one.
pub(crate) fn reading_copy_of(subject: &Subject) -> Option<ReadingCopyLink> {
    (subject.kind == READING_COPY).then(|| ReadingCopyLink::from(subject.id.as_str()))
}

#[async_trait]
impl HearsGuestAccess for AssetsCore {
    type Refused = AssetsError;

    /// Lets a guest see the images of the reading copy they joined, with or without an account, as the guests tell it.
    /// A copy deleted lets nobody in, as its tombstone keeps a late guest out;
    /// a subject of another kind shows no images here, and is passed by.
    async fn let_guest_in(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), AssetsError> {
        if reading_copy_of(subject).is_none() {
            return Ok(());
        }

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .let_in(transaction, guest, subject, version, told_at)
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Shuts a guest out of what they joined, as the guests tell it; a subject other than a reading copy is passed by,
    /// as nobody is let in to one here.
    async fn shut_guest_out(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), AssetsError> {
        if reading_copy_of(subject).is_none() {
            return Ok(());
        }

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .shut_out(transaction, guest, subject, version, told_at)
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Forgets a guest on the reading copy they joined, as the guests forgot them; a subject of another kind
    /// is passed by, as nobody is let in to one here.
    async fn forget_guest(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), AssetsError> {
        if reading_copy_of(subject).is_none() {
            return Ok(());
        }

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .forget_guest(transaction, guest, subject, at)
                .await?;

            Ok::<_, AssetsError>(())
        })
    }
}
