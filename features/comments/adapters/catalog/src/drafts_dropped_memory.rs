use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use comments_core::{CatalogError, ClosedReadingCopy, DraftsDropped, ReadingCopyLink};
use readings_support::ReadingCopyOpenings;
use time::{Duration, OffsetDateTime};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

type Dropped = HashMap<ReadingCopyLink, OffsetDateTime>;

/// Which closed reading copies had their drafts dropped, in memory,
/// beside what is kept of the copies themselves.
pub struct InMemoryDraftsDropped {
    dropped: Arc<RwLock<Dropped>>,
    openings: Arc<dyn ReadingCopyOpenings>,
}

impl InMemoryDraftsDropped {
    /// The drafts dropped, beside the openings of the copies they were dropped from.
    pub fn new(openings: Arc<dyn ReadingCopyOpenings>) -> Self {
        Self {
            dropped: Arc::default(),
            openings,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Dropped> {
        self.dropped.read().expect("drafts dropped lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Dropped> {
        self.dropped.write().expect("drafts dropped lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let dropped = self.read().clone();
        let into_dropped = self.dropped.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_dropped.write().expect("drafts dropped lock poisoned") = dropped;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl DraftsDropped for InMemoryDraftsDropped {
    async fn closed_with_drafts_left(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<ClosedReadingCopy>, CatalogError> {
        let closed = self
            .openings
            .closed_before(None, by + Duration::NANOSECOND)
            .await
            .map_err(CatalogError::backend)?;
        let asked: Vec<&str> = closed.iter().map(String::as_str).collect();
        let mut openings = self
            .openings
            .openings_of(None, &asked)
            .await
            .map_err(CatalogError::backend)?;
        let dropped = self.read();

        Ok(closed
            .into_iter()
            .filter_map(|copy| {
                let closed_at = openings.remove(&copy)?.open_until?;
                let copy = ReadingCopyLink::from(copy);

                (dropped.get(&copy) != Some(&closed_at))
                    .then_some(ClosedReadingCopy { copy, closed_at })
            })
            .take(at_most)
            .collect())
    }

    async fn mark_drafts_dropped(
        &self,
        transaction: &mut Transaction,
        closed: &ClosedReadingCopy,
    ) -> Result<(), CatalogError> {
        let known = self
            .openings
            .opening_of(Some(&mut *transaction), closed.copy.as_str())
            .await
            .map_err(CatalogError::backend)?;
        if known.is_none() {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        self.write().insert(closed.copy.clone(), closed.closed_at);

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().remove(copy);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use readings_support::{InMemoryKnownReadingCopies, KnownReadingCopies};
    use tombstones::{InMemoryTombstones, Tombstones};
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::drafts_dropped_suite::BesideTheCopies;
    use crate::workbench::Workbench;

    struct InMemoryBeside {
        drafts_dropped: InMemoryDraftsDropped,
        copies: Arc<InMemoryKnownReadingCopies>,
    }

    impl BesideTheCopies for InMemoryBeside {
        fn drafts_dropped(&self) -> &dyn DraftsDropped {
            &self.drafts_dropped
        }

        fn copies(&self) -> &dyn KnownReadingCopies {
            &*self.copies
        }
    }

    struct InMemory(InMemoryBeside, InMemoryTransactions, InMemoryTombstones);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryBeside;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();
            let copies = Arc::new(InMemoryKnownReadingCopies::new(tombstones.clone()));

            Self(
                InMemoryBeside {
                    drafts_dropped: InMemoryDraftsDropped::new(copies.clone()),
                    copies,
                },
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

    crate::drafts_dropped_suite::drafts_dropped_conformance_tests!(InMemory);
}
