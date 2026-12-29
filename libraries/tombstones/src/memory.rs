use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::{Tombstones, TombstonesError};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

type Laid = HashMap<(String, String), OffsetDateTime>;

/// The tombstones a feature lays, in memory.
/// What a transaction wrote is undone when it rolls back.
/// A clone shares the same tombstones, as the stores of one feature share one table.
#[derive(Clone, Debug, Default)]
pub struct InMemoryTombstones {
    laid: Arc<RwLock<Laid>>,
}

impl InMemoryTombstones {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Laid> {
        self.laid.read().expect("tombstones lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Laid> {
        self.laid.write().expect("tombstones lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), TombstonesError> {
        let laid = self.read().clone();
        let into_laid = self.laid.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_laid.write().expect("tombstones lock poisoned") = laid;
        })
        .map_err(TombstonesError::backend)
    }
}

#[async_trait]
impl Tombstones for InMemoryTombstones {
    async fn lay(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), TombstonesError> {
        self.undo_on_rollback(transaction)?;
        self.write()
            .entry((kind.to_owned(), id.to_owned()))
            .or_insert(at);

        Ok(())
    }

    async fn lay_again(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), TombstonesError> {
        self.undo_on_rollback(transaction)?;
        let mut laid = self.write();
        let laid_at = laid.entry((kind.to_owned(), id.to_owned())).or_insert(at);
        *laid_at = (*laid_at).max(at);

        Ok(())
    }

    async fn laid_among(
        &self,
        _within: Option<&mut Transaction>,
        kind: &str,
        ids: &[&str],
    ) -> Result<HashSet<String>, TombstonesError> {
        let laid = self.read();

        Ok(ids
            .iter()
            .filter(|id| laid.contains_key(&(kind.to_owned(), (**id).to_owned())))
            .map(|id| (*id).to_owned())
            .collect())
    }

    async fn laid_at(
        &self,
        _within: Option<&mut Transaction>,
        kind: &str,
        id: &str,
    ) -> Result<Option<OffsetDateTime>, TombstonesError> {
        Ok(self.read().get(&(kind.to_owned(), id.to_owned())).copied())
    }

    async fn forget_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, TombstonesError> {
        self.undo_on_rollback(transaction)?;
        let mut laid = self.write();

        let oldest: BTreeMap<(OffsetDateTime, String, String), (String, String)> = laid
            .iter()
            .filter(|(_, at)| **at < before)
            .map(|((kind, id), at)| ((*at, kind.clone(), id.clone()), (kind.clone(), id.clone())))
            .collect();
        let forgotten: Vec<(String, String)> = oldest
            .into_values()
            .take(usize::try_from(at_most).unwrap_or(usize::MAX))
            .collect();
        for tombstone in &forgotten {
            laid.remove(tombstone);
        }

        Ok(forgotten.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryTombstones, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryTombstones;

        async fn setup() -> Self {
            Self(InMemoryTombstones::new(), InMemoryTransactions::new())
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
