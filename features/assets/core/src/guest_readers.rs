use async_trait::async_trait;
use eventsourcing::GuestId;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::catalog::CatalogError;
use crate::uses::ReadingCopyLink;

/// Which reading copy each guest joined, as the guests tell it.
///
/// A reading copy deleted forgets its guests, and leaves a tombstone behind,
/// so a guest heard of only after it was deleted is kept nowhere.
// TODO G8: a guest forgotten here too, once the guests forget them, with a tombstone of their own.
#[async_trait]
pub trait GuestReaders: Send + Sync {
    /// Keeps that a guest joined a reading copy. A guest heard of again keeps the copy first heard,
    /// and a guest of a copy already deleted is kept nowhere.
    async fn joined(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError>;

    /// The reading copy a guest joined; none for a guest never heard of.
    async fn copy_of(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
    ) -> Result<Option<ReadingCopyLink>, CatalogError>;

    /// Forgets every guest of a reading copy deleted, and lays a tombstone at `at`.
    async fn copy_deleted(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the tombstones laid before `before`, the oldest first, at most `at_most` of them.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;
}
