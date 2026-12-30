use std::collections::HashSet;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::AccountId;
use feedback_core::{CatalogError, Subject, WatchCatalog};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// Who watches what, in memory.
#[derive(Debug, Default)]
pub struct InMemoryWatchCatalog {
    watches: Arc<RwLock<HashSet<(AccountId, Subject)>>>,
}

impl InMemoryWatchCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, HashSet<(AccountId, Subject)>> {
        self.watches.read().expect("watches lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, HashSet<(AccountId, Subject)>> {
        self.watches.write().expect("watches lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let watches = self.read().clone();
        let into = self.watches.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("watches lock poisoned") = watches;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl WatchCatalog for InMemoryWatchCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        watched: &[Subject],
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        kept.retain(|(watcher, _)| watcher != account);
        kept.extend(
            watched
                .iter()
                .map(|subject| (account.clone(), subject.clone())),
        );

        Ok(())
    }

    async fn watchers_of(&self, subject: &Subject) -> Result<Vec<AccountId>, CatalogError> {
        Ok(self
            .read()
            .iter()
            .filter(|(_, watched)| watched == subject)
            .map(|(account, _)| account.clone())
            .collect())
    }

    async fn ids_after(
        &self,
        after: Option<AccountId>,
        at_most: usize,
    ) -> Result<Vec<AccountId>, CatalogError> {
        let mut found: Vec<AccountId> = self
            .read()
            .iter()
            .map(|(account, _)| account.clone())
            .filter(|account| {
                after
                    .as_ref()
                    .is_none_or(|last| account.as_str() > last.as_str())
            })
            .collect::<HashSet<AccountId>>()
            .into_iter()
            .collect();
        found.sort_by(|one, other| one.as_str().cmp(other.as_str()));
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self
            .read()
            .iter()
            .map(|(account, _)| account)
            .collect::<HashSet<&AccountId>>()
            .len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tombstones::{InMemoryTombstones, Tombstones};
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::workbench::Workbench;

    struct InMemory(
        InMemoryWatchCatalog,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryWatchCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryWatchCatalog::new(),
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

    crate::watches_suite::watches_conformance_tests!(InMemory);
}
