use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use rebuilds_core::{CatalogError, RebuildCatalog};
use rebuilds_support::ListRebuildDTO;
use transactions::Transaction;

#[derive(Debug, Default)]
pub struct InMemoryRebuildCatalog {
    kept: Arc<RwLock<BTreeMap<String, ListRebuildDTO>>>,
}

impl InMemoryRebuildCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, BTreeMap<String, ListRebuildDTO>> {
        self.kept.read().expect("rebuild catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, BTreeMap<String, ListRebuildDTO>> {
        self.kept.write().expect("rebuild catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self.read().clone();
        let into_kept = self.kept.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_kept.write().expect("rebuild catalog lock poisoned") = kept;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl RebuildCatalog for InMemoryRebuildCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        rebuild: &ListRebuildDTO,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;

        let mut kept = self.write();
        if kept
            .get(&rebuild.list)
            .is_none_or(|known| known.changes < rebuild.changes)
        {
            kept.insert(rebuild.list.clone(), rebuild.clone());
        }

        Ok(())
    }

    async fn all(&self) -> Result<Vec<ListRebuildDTO>, CatalogError> {
        let mut all: Vec<ListRebuildDTO> = self.read().values().cloned().collect();
        all.sort_by(|a, b| (&a.feature, &a.list).cmp(&(&b.feature, &b.list)));

        Ok(all)
    }

    async fn of(&self, list: &str) -> Result<Option<ListRebuildDTO>, CatalogError> {
        Ok(self.read().get(list).cloned())
    }

    async fn running(&self) -> Result<u64, CatalogError> {
        Ok(self
            .read()
            .values()
            .filter(|rebuild| rebuild.is_running())
            .count() as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory {
        transactions: InMemoryTransactions,
        catalog: InMemoryRebuildCatalog,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryRebuildCatalog;

        async fn setup() -> Self {
            Self {
                transactions: InMemoryTransactions::new(),
                catalog: InMemoryRebuildCatalog::new(),
            }
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {}
    }

    crate::suite::conformance_tests!(InMemory);
}
