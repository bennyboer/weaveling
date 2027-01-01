use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

use crate::{KnownOutlines, OutlinedSection, OutlinesError};

mod snapshotted;

type Rows = HashMap<String, (Vec<OutlinedSection>, Version)>;

/// What a feature keeps of the works' outlines, in memory.
/// What a transaction wrote is undone when it rolls back.
#[derive(Debug)]
pub struct InMemoryKnownOutlines {
    rows: Arc<RwLock<Rows>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownOutlines {
    /// Keeps the outlines in memory, and lays their tombstones among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            rows: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Rows> {
        self.rows.read().expect("known outlines lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Rows> {
        self.rows.write().expect("known outlines lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), OutlinesError> {
        let rows = self.read().clone();
        let into_rows = self.rows.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_rows.write().expect("known outlines lock poisoned") = rows;
        })
        .map_err(OutlinesError::backend)
    }
}

#[async_trait]
impl KnownOutlines for InMemoryKnownOutlines {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &str,
        sections: &[OutlinedSection],
        version: Version,
    ) -> Result<bool, OutlinesError> {
        self.undo_on_rollback(transaction)?;
        if self
            .tombstones
            .is_laid(Some(transaction), crate::TOMBSTONE_KIND, project)
            .await
            .map_err(OutlinesError::backend)?
        {
            return Ok(false);
        }

        let mut rows = self.write();
        if rows.get(project).is_some_and(|(_, kept)| *kept >= version) {
            return Ok(false);
        }
        rows.insert(project.to_owned(), (sections.to_vec(), version));

        Ok(true)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), OutlinesError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, project, at)
            .await
            .map_err(OutlinesError::backend)?;
        self.write().remove(project);

        Ok(())
    }

    async fn sections_of(
        &self,
        _within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<Option<Vec<OutlinedSection>>, OutlinesError> {
        Ok(self
            .read()
            .get(project)
            .map(|(sections, _)| sections.clone()))
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(
        InMemoryKnownOutlines,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryKnownOutlines;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownOutlines::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.1
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
