use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use feedback_core::{CatalogError, KnownReadingCopies, KnownReadingCopy, ReadingCopyLink};
use time::OffsetDateTime;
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
    tombstones: HashMap<ReadingCopyLink, OffsetDateTime>,
}

#[derive(Debug, Default)]
pub struct InMemoryKnownReadingCopies {
    copies: Arc<RwLock<Copies>>,
}

impl InMemoryKnownReadingCopies {
    pub fn new() -> Self {
        Self::default()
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
        self.undo_on_rollback(transaction)?;
        let mut copies = self.write();

        let newer = !copies.tombstones.contains_key(copy)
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
        let mut copies = self.write();

        copies.kept.remove(copy);
        copies.tombstones.entry(copy.clone()).or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut copies = self.write();

        let oldest: BTreeMap<(OffsetDateTime, ReadingCopyLink), ()> = copies
            .tombstones
            .iter()
            .filter(|(_, laid)| **laid < before)
            .map(|(copy, laid)| ((*laid, copy.clone()), ()))
            .collect();
        let forgotten: Vec<ReadingCopyLink> = oldest
            .into_keys()
            .map(|(_, copy)| copy)
            .take(usize::try_from(at_most).unwrap_or(usize::MAX))
            .collect();
        for copy in &forgotten {
            copies.tombstones.remove(copy);
        }

        Ok(forgotten.len() as u64)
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
        _transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<bool, CatalogError> {
        Ok(self.read().tombstones.contains_key(copy))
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
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::workbench::Workbench;

    struct InMemory(InMemoryKnownReadingCopies, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownReadingCopies;

        async fn setup() -> Self {
            Self(
                InMemoryKnownReadingCopies::new(),
                InMemoryTransactions::new(),
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::reading_copies_suite::reading_copies_conformance_tests!(InMemory);
}
