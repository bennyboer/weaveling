use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use eventsourcing::Version;
use readings_support::{
    InMemoryKnownReadingCopies, KnownReadingCopies, Opening, ReadingCopiesError,
    ReadingCopyOpenings,
};
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::Transaction;

/// The reading copies heard of, kept in memory, which can be told to miss the next lookup.
/// So a test lets a copy be heard of just after a request looked for it and found nothing.
/// They can also be told to read as closed inside a transaction,
/// so a test lets a copy close just after a request looked at it outside one.
pub struct LateHeardCopies {
    kept: Arc<InMemoryKnownReadingCopies>,
    missing_once: AtomicBool,
    closed_within: AtomicBool,
}

impl LateHeardCopies {
    /// The copies, their tombstones laid among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: Arc::new(InMemoryKnownReadingCopies::new(tombstones)),
            missing_once: AtomicBool::default(),
            closed_within: AtomicBool::default(),
        }
    }

    /// The copies as they are kept, without missing or closing any.
    pub fn as_kept(&self) -> Arc<InMemoryKnownReadingCopies> {
        self.kept.clone()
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
    async fn remember_opening(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        project: &str,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), ReadingCopiesError> {
        self.kept
            .remember_opening(transaction, copy, project, open_until, version)
            .await
    }

    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), ReadingCopiesError> {
        self.kept
            .remember_name(transaction, copy, project, name, version)
            .await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        at: OffsetDateTime,
    ) -> Result<(), ReadingCopiesError> {
        self.kept.forget(transaction, copy, at).await
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashSet<String>, ReadingCopiesError> {
        self.kept.deleted_among(within, copies).await
    }
}

#[async_trait]
impl ReadingCopyOpenings for LateHeardCopies {
    async fn openings_of(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashMap<String, Opening>, ReadingCopiesError> {
        if self.missing_once.swap(false, Ordering::SeqCst) {
            return Ok(HashMap::new());
        }
        let closed = within.is_some() && self.closed_within.load(Ordering::SeqCst);
        let mut openings = self.kept.openings_of(within, copies).await?;
        if closed {
            for opening in openings.values_mut() {
                opening.open_until = Some(OffsetDateTime::UNIX_EPOCH);
            }
        }

        Ok(openings)
    }

    async fn closed_before(
        &self,
        within: Option<&mut Transaction>,
        before: OffsetDateTime,
    ) -> Result<Vec<String>, ReadingCopiesError> {
        self.kept.closed_before(within, before).await
    }
}
