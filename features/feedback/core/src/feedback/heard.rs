use accounts_support::{KeepsAccountNames, KnownAccounts};
use eventsourcing::GuestId;
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::catalog::KnownReadingCopy;
use crate::error::FeedbackError;
use crate::feedback;
use crate::feedback::FeedbackCore;
use crate::link::{KnownProjectGuestLink, ReadingCopyLink};

/// The names accounts signed up with name whoever gave feedback.
impl KeepsAccountNames for FeedbackCore {
    type Refused = FeedbackError;

    fn kept_accounts(&self) -> &dyn KnownAccounts {
        &*self.accounts.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}

impl FeedbackCore {
    /// Keeps the name a guest without an account goes by, as the guests told it at a version of the guest,
    /// on joining or renamed since.
    pub async fn remember_guest_name(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guests
                .keep_name(transaction, guest, name, version)
                .await?;

            Ok(())
        })
    }

    /// Forgets the name a guest without an account went by, as the guests forgot them, so what they gave
    /// is named by nobody from then on; what they submitted stays.
    pub async fn forget_guest_name(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guests.forget(transaction, guest, at).await?;

            Ok(())
        })
    }

    /// Keeps that a guest joined as whom their project knows, as the guests told it at a time.
    pub async fn remember_guest_known_as(
        &self,
        within: Option<&mut Transaction>,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.project_guests
                .keep_joined_guest(transaction, known, guest, known_since, version)
                .await?;

            Ok(())
        })
    }

    /// Keeps whether whom a project knows consents to be told of mentions by mail,
    /// as the guests told it at a time and a version of them.
    pub async fn remember_consent_to_mentions(
        &self,
        within: Option<&mut Transaction>,
        known: &KnownProjectGuestLink,
        consents: bool,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.project_guests
                .keep_consent_to_mentions(transaction, known, consents, known_since, version)
                .await?;

            Ok(())
        })
    }

    /// Lets go of a guest who left whom their project knows, as the guests told it at a time and a version of them.
    pub async fn let_go_of_guest_known_as(
        &self,
        within: Option<&mut Transaction>,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.project_guests
                .let_go_of_guest(transaction, known, guest, known_since, version)
                .await?;

            Ok(())
        })
    }

    /// Forgets whom a project knows, with every guest they joined as, as the guests forgot them at a time.
    pub async fn forget_known_project_guest(
        &self,
        within: Option<&mut Transaction>,
        known: &KnownProjectGuestLink,
        at: OffsetDateTime,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.project_guests.forget(transaction, known, at).await?;

            Ok(())
        })
    }

    /// Keeps a reading copy as the readings told it at a version of it: its project, and until when it is open.
    /// Once kept, the drafts that waited on it are settled: each that fits it becomes an ordinary draft,
    /// any other is dropped. A copy deleted, or told by a message older than one kept, is not kept again.
    pub async fn remember_reading_copy(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyLink,
        known: &KnownReadingCopy,
        version: u64,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            if self
                .reading_copies
                .keep(transaction, copy, known, version)
                .await?
            {
                self.settle_drafts_pending_on(transaction, copy, known)
                    .await?;
            }

            Ok(())
        })
    }

    /// Forgets a deleted reading copy, and who was let in to it, so a late message about either does not bring them back,
    /// and drops the drafts that waited on it.
    pub async fn forget_reading_copy(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.reading_copies.forget(transaction, copy, at).await?;
            self.drop_drafts_pending_on(transaction, copy).await?;
            self.guest_access
                .subject_gone(transaction, &feedback::letting_in::as_subject(copy), at)
                .await?;

            Ok(())
        })
    }

    /// Forgets, in batches, the tombstones laid long enough ago that no message about them can still arrive:
    /// those of deleted reading copies, their guests', of deleted accounts' names, of accounts that left a project,
    /// of forgotten guests' names, of whom projects forgot as their guests, and of writers who are gone.
    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, FeedbackError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            let reading_copies = self
                .reading_copies
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let names = self
                .accounts
                .kept
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let guest_access = self
                .guest_access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let guests = self
                .guests
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            let project_guests = self
                .project_guests
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let writers = self
                .feedback
                .forget_writer_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(reading_copies + names + access + guest_access + guests + project_guests + writers)
        })
    }
}
