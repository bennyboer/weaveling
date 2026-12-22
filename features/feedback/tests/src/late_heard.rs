use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use feedback_catalog::InMemoryKnownReadingCopies;
use feedback_core::{CatalogError, KnownReadingCopies, KnownReadingCopy, ReadingCopyLink};
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transacting::Transaction;

/// The reading copies heard of, kept in memory, which can be told to miss the next lookup.
/// So a test lets a copy be heard of just after a request looked for it and found nothing.
/// They can also be told to read as closed inside a transaction,
/// so a test lets a copy close just after a request looked at it outside one.
pub struct LateHeardCopies {
    kept: InMemoryKnownReadingCopies,
    missing_once: AtomicBool,
    closed_within: AtomicBool,
}

impl LateHeardCopies {
    /// The copies, their tombstones laid among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: InMemoryKnownReadingCopies::new(tombstones),
            missing_once: AtomicBool::default(),
            closed_within: AtomicBool::default(),
        }
    }

    /// Lets the next lookup find none of the copies asked for, as if they were not heard of yet.
    pub fn miss_the_next_lookup(&self) {
        self.missing_once.store(true, Ordering::SeqCst);
    }

    /// Lets every lookup inside a transaction find the copies closed, as if they closed meanwhile.
    pub fn close_for_lookups_within(&self) {
        self.closed_within.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl KnownReadingCopies for LateHeardCopies {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        known: &KnownReadingCopy,
        version: u64,
    ) -> Result<bool, CatalogError> {
        self.kept.keep(transaction, copy, known, version).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept.forget(transaction, copy, at).await
    }

    async fn closed_with_drafts_left(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<ReadingCopyLink>, CatalogError> {
        self.kept.closed_with_drafts_left(by, at_most).await
    }

    async fn mark_drafts_dropped(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        self.kept.mark_drafts_dropped(transaction, copy).await
    }

    async fn is_deleted(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<bool, CatalogError> {
        self.kept.is_deleted(transaction, copy).await
    }

    async fn known(
        &self,
        within: Option<&mut Transaction>,
        copies: &[ReadingCopyLink],
    ) -> Result<HashMap<ReadingCopyLink, KnownReadingCopy>, CatalogError> {
        if self.missing_once.swap(false, Ordering::SeqCst) {
            return Ok(HashMap::new());
        }
        let closed = within.is_some() && self.closed_within.load(Ordering::SeqCst);
        let mut known = self.kept.known(within, copies).await?;
        if closed {
            for copy in known.values_mut() {
                copy.open_until = Some(OffsetDateTime::UNIX_EPOCH);
            }
        }

        Ok(known)
    }
}
