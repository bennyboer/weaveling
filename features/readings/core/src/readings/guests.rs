use async_trait::async_trait;
use eventsourcing::{Agent, AggregateId, ServiceError};
use guests_support::{HearsGuestAccess, Subject};
use time::OffsetDateTime;
use transacting::Transaction;

use crate::error::ReadingsError;
use crate::id::ReadingCopyId;
use crate::readings::ReadingsCore;

/// The kind a reading copy is told by, as a subject guests are let in to.
const READING_COPY: &str = "reading_copy";

/// A reading copy, as a subject guests are let in to.
pub(crate) fn as_subject(copy: &ReadingCopyId) -> Subject {
    Subject::new(READING_COPY, &copy.to_string())
}

#[async_trait]
impl HearsGuestAccess for ReadingsCore {
    type Refused = ReadingsError;

    /// Lets a guest read the reading copy they joined, with or without an account, as the guests tell it.
    /// A copy never made lets nobody in, nor does one deleted, whose tombstone keeps a late guest out;
    /// a subject of another kind is no copy, and is passed by.
    async fn let_guest_in(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), ReadingsError> {
        if subject.kind != READING_COPY {
            return Ok(());
        }
        let Ok(copy) = subject.id.parse::<ReadingCopyId>() else {
            return Ok(());
        };
        match self.events.latest(&AggregateId::from(&copy)).await {
            Ok(standing) => {
                if standing.state.is_deleted() {
                    return Ok(());
                }
            }
            Err(ServiceError::NotFound { .. }) => return Ok(()),
            Err(failed) => return Err(failed.into()),
        }

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .let_in(transaction, guest, subject, version, told_at)
                .await?;

            Ok(())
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
    ) -> Result<(), ReadingsError> {
        if subject.kind != READING_COPY {
            return Ok(());
        }

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .shut_out(transaction, guest, subject, version, told_at)
                .await?;

            Ok(())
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
    ) -> Result<(), ReadingsError> {
        if subject.kind != READING_COPY {
            return Ok(());
        }

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_access
                .forget_guest(transaction, guest, subject, at)
                .await?;

            Ok(())
        })
    }
}
