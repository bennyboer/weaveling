use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use feedback_catalog::InMemoryReadingCopyCatalog;
use feedback_core::{CatalogError, KnownReadingCopy, ReadingCopyCatalog, ReadingCopyLink};
use time::OffsetDateTime;
use transacting::Transaction;

/// The reading copies heard of, kept in memory, which can be told to miss the next lookup.
/// So a test lets a copy be heard of just after a request looked for it and found nothing.
#[derive(Default)]
pub struct LateHeardCopies {
    kept: InMemoryReadingCopyCatalog,
    missing_once: AtomicBool,
}

impl LateHeardCopies {
    /// Lets the next lookup find none of the copies asked for, as if they were not heard of yet.
    pub fn miss_the_next_lookup(&self) {
        self.missing_once.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl ReadingCopyCatalog for LateHeardCopies {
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

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.kept
            .forget_tombstones_laid_before(transaction, before, at_most)
            .await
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

        self.kept.known(within, copies).await
    }
}
