use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use feedback_core::{CatalogError, KnownReadingCopies, KnownReadingCopy, ReadingCopyLink};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transacting::Transaction;

#[derive(Debug, Clone)]
struct Kept {
    known: KnownReadingCopy,
    version: u64,
    drafts_dropped: bool,
}

#[derive(Debug, Clone, Default)]
struct Copies {
    kept: HashMap<ReadingCopyLink, Kept>,
}

/// The reading copies heard of, in memory, with a tombstone for each one deleted among the feature's own.
#[derive(Debug)]
pub struct InMemoryKnownReadingCopies {
    copies: Arc<RwLock<Copies>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownReadingCopies {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            copies: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Copies> {
        self.copies.read().expect("copy catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Copies> {
        self.copies.write().expect("copy catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let copies = self.read().clone();
        let into_copies = self.copies.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_copies.write().expect("copy catalog lock poisoned") = copies;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl KnownReadingCopies for InMemoryKnownReadingCopies {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        known: &KnownReadingCopy,
        version: u64,
    ) -> Result<bool, CatalogError> {
        let deleted = self.is_deleted(transaction, copy).await?;
        self.undo_on_rollback(transaction)?;
        let mut copies = self.write();

        let newer = !deleted
            && copies
                .kept
                .get(copy)
                .is_none_or(|kept| kept.version < version);
        if newer {
            copies.kept.insert(
                copy.clone(),
                Kept {
                    known: known.clone(),
                    version,
                    drafts_dropped: false,
                },
            );
        }

        Ok(newer)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().kept.remove(copy);

        self.tombstones
            .lay(
                transaction,
                crate::tombstone_kinds::READING_COPY,
                copy.as_str(),
                at,
            )
            .await
            .map_err(CatalogError::backend)
    }

    async fn closed_with_drafts_left(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<ReadingCopyLink>, CatalogError> {
        let copies = self.read();
        let mut closed: Vec<(OffsetDateTime, ReadingCopyLink)> = copies
            .kept
            .iter()
            .filter(|(_, kept)| !kept.drafts_dropped)
            .filter_map(|(copy, kept)| {
                kept.known
                    .open_until
                    .filter(|until| *until <= by)
                    .map(|until| (until, copy.clone()))
            })
            .collect();
        closed.sort();

        Ok(closed
            .into_iter()
            .take(at_most)
            .map(|(_, copy)| copy)
            .collect())
    }

    async fn mark_drafts_dropped(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if let Some(kept) = self.write().kept.get_mut(copy) {
            kept.drafts_dropped = true;
        }

        Ok(())
    }

    async fn is_deleted(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<bool, CatalogError> {
        self.tombstones
            .is_laid(
                Some(transaction),
                crate::tombstone_kinds::READING_COPY,
                copy.as_str(),
            )
            .await
            .map_err(CatalogError::backend)
    }

    async fn known(
        &self,
        _within: Option<&mut Transaction>,
        asked: &[ReadingCopyLink],
    ) -> Result<HashMap<ReadingCopyLink, KnownReadingCopy>, CatalogError> {
        let copies = self.read();

        Ok(asked
            .iter()
            .filter_map(|copy| {
                copies
                    .kept
                    .get(copy)
                    .map(|kept| (copy.clone(), kept.known.clone()))
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tombstones::{InMemoryTombstones, Tombstones};
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::workbench::Workbench;

    struct InMemory(
        InMemoryKnownReadingCopies,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownReadingCopies;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownReadingCopies::new(tombstones.clone()),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::reading_copies_suite::reading_copies_conformance_tests!(InMemory);
}
