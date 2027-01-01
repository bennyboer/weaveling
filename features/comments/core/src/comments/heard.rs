use accounts_support::{KeepsAccountNames, KnownAccounts};
use clock::Clock;
use eventsourcing::{GuestId, Version};
use readings_support::{HearsReadingCopies, KeepsReadingCopies, KnownReadingCopies};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::catalog::KnownReadingCopy;
use crate::comments;
use crate::comments::CommentsCore;
use crate::error::CommentsError;
use crate::link::{KnownProjectGuestLink, ReadingCopyLink};

/// The names accounts signed up with name whoever gave comments.
impl KeepsAccountNames for CommentsCore {
    type Refused = CommentsError;

    fn kept_accounts(&self) -> &dyn KnownAccounts {
        &*self.accounts.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}

/// The reading copies as the readings told them, kept through readings-support.
impl KeepsReadingCopies for CommentsCore {
    type Refused = CommentsError;

    fn kept_reading_copies(&self) -> &dyn KnownReadingCopies {
        &*self.reading_copies.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

impl CommentsCore {
    /// Keeps the name a guest without an account goes by, as the guests told it at a version of the guest,
    /// on joining or renamed since.
    pub async fn remember_guest_name(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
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
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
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
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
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
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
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
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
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
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.project_guests.forget(transaction, known, at).await?;

            Ok(())
        })
    }

    /// Keeps a reading copy as the readings told it at a version of it: its project, and until when it is open.
    /// Then the drafts that waited on it are settled against the copy as it is kept: each that fits it becomes
    /// an ordinary draft, any other is dropped. A copy deleted, or told by a message older than one kept,
    /// is not kept again; a deleted one settles nothing.
    pub async fn remember_reading_copy(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyLink,
        known: &KnownReadingCopy,
        version: u64,
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            HearsReadingCopies::remember_reading_copy_opening(
                self,
                Some(&mut *transaction),
                copy.as_str(),
                known.project.as_str(),
                known.open_until,
                Version::of(version),
            )
            .await?;
            if let Some(kept) = self
                .reading_copies
                .openings
                .opening_of(Some(&mut *transaction), copy.as_str())
                .await?
            {
                self.settle_drafts_pending_on(transaction, copy, &KnownReadingCopy::of(kept))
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
    ) -> Result<(), CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            HearsReadingCopies::forget_reading_copy(
                self,
                Some(&mut *transaction),
                copy.as_str(),
                at,
            )
            .await?;
            self.drafts_dropped.forget(transaction, copy).await?;
            self.drop_drafts_pending_on(transaction, copy).await?;
            self.guest_access
                .subject_gone(transaction, &comments::letting_in::as_subject(copy), at)
                .await?;

            Ok(())
        })
    }

    /// Forgets, in batches, the tombstones laid long enough ago that no message about them can still arrive:
    /// those of deleted reading copies, of deleted accounts, of forgotten guests and of whom projects forgot as their guests,
    /// which lie among the feature's own, and those kept apart: of accounts that left a project,
    /// of the reading copies guests were let in to, and of writers who are gone.
    /// Forgets whole the comments deleted before the time given, at most `at_most` of them,
    /// their events and the mark of when they ended. Tells how many it looked at.
    pub async fn forget_ended_comments(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CommentsError> {
        Ok(self
            .service
            .forget_ended_before(&*self.transactions, before, at_most)
            .await?)
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CommentsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let laid = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let guest_access = self
                .guest_access
                .forget_guest_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let writers = self
                .comments
                .forget_writer_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(laid + access + guest_access + writers)
        })
    }
}
