use eventsourcing::{AccountId, GuestId};
use time::OffsetDateTime;
use transacting::Transaction;

use crate::catalog::KnownReadingCopy;
use crate::error::FeedbackError;
use crate::feedback;
use crate::feedback::FeedbackCore;
use crate::link::ReadingCopyLink;

impl FeedbackCore {
    /// Keeps the name an account signed up with, so its feedback names it.
    pub async fn name_heard(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        name: &str,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.names.remember_name(transaction, account, name).await?;

            Ok(())
        })
    }

    /// Forgets a deleted account's name, so its feedback names nobody from now on.
    pub async fn account_gone(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.names.forget_name(transaction, account, at).await?;

            Ok(())
        })
    }

    /// Keeps the name a guest without an account goes by, as the guests told it at a version of the guest,
    /// on joining or renamed since.
    pub async fn guest_named(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_names
                .named(transaction, guest, name, version)
                .await?;

            Ok(())
        })
    }

    /// Forgets the name a guest without an account went by, as the guests forgot them, so what they gave
    /// is named by nobody from then on; what they submitted stays.
    pub async fn guest_forgotten(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_names.forget(transaction, guest, at).await?;

            Ok(())
        })
    }

    /// Keeps a reading copy as the readings told it at a version of it: its project, and until when it is open.
    pub async fn reading_copy_heard(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyLink,
        known: &KnownReadingCopy,
        version: u64,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.copies.keep(transaction, copy, known, version).await?;

            Ok(())
        })
    }

    /// Forgets a deleted reading copy, and who was let in to it, so a late message about either does not bring them back.
    pub async fn reading_copy_deleted(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.copies.forget(transaction, copy, at).await?;
            self.guest_access
                .subject_gone(transaction, &feedback::letting_in::as_subject(copy), at)
                .await?;

            Ok(())
        })
    }

    /// Forgets, in batches, the tombstones laid long enough ago that no message about them can still arrive:
    /// those of deleted reading copies, their guests', of deleted accounts' names, of accounts that left a project,
    /// and of forgotten guests' names.
    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, FeedbackError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            let reading_copies = self
                .copies
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let names = self
                .names
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let guests = self
                .guest_access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let guest_names = self
                .guest_names
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(reading_copies + names + access + guests + guest_names)
        })
    }
}
