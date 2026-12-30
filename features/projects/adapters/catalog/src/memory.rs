use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use projects_core::{CatalogError, ProjectCatalog, ProjectId, ProjectSummary};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

use crate::TOMBSTONE_KIND;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

type Listed = HashMap<ProjectId, ProjectSummary>;

#[derive(Debug)]
pub struct InMemoryProjectCatalog {
    tombstones: InMemoryTombstones,
    listed: Arc<RwLock<Listed>>,
}

impl InMemoryProjectCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            tombstones,
            listed: Arc::default(),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Listed> {
        self.listed.read().expect("project catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Listed> {
        self.listed.write().expect("project catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let listed = self.read().clone();
        let into_listed = self.listed.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_listed.write().expect("project catalog lock poisoned") = listed;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl ProjectCatalog for InMemoryProjectCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &ProjectSummary,
    ) -> Result<(), CatalogError> {
        if self
            .tombstones
            .is_laid(
                Some(&mut *transaction),
                TOMBSTONE_KIND,
                &summary.id.to_string(),
            )
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let mut listed = self.write();
        if listed
            .get(&summary.id)
            .is_none_or(|known| known.version <= summary.version)
        {
            listed.insert(summary.id, summary.clone());
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, TOMBSTONE_KIND, &id.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;
        self.undo_on_rollback(transaction)?;
        self.write().remove(id);

        Ok(())
    }

    async fn all(&self) -> Result<Vec<ProjectSummary>, CatalogError> {
        let mut found: Vec<ProjectSummary> = self
            .read()
            .values()
            .filter(|summary| summary.trashed_until.is_none())
            .cloned()
            .collect();
        found.sort_by_key(|summary| std::cmp::Reverse(summary.id));

        Ok(found)
    }

    async fn in_the_trash(&self) -> Result<Vec<ProjectSummary>, CatalogError> {
        let mut found: Vec<ProjectSummary> = self
            .read()
            .values()
            .filter(|summary| summary.trashed_until.is_some())
            .cloned()
            .collect();
        found.sort_by_key(|summary| (summary.trashed_until, summary.id));

        Ok(found)
    }

    async fn ids_after(
        &self,
        after: Option<ProjectId>,
        at_most: usize,
    ) -> Result<Vec<ProjectId>, CatalogError> {
        let mut found: Vec<ProjectId> = self
            .read()
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(ProjectId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.read().len() as u64)
    }

    async fn among(&self, ids: &[ProjectId]) -> Result<Vec<ProjectSummary>, CatalogError> {
        let listed = self.read();
        let mut found: Vec<ProjectSummary> = ids
            .iter()
            .filter_map(|id| listed.get(id))
            .filter(|summary| summary.trashed_until.is_none())
            .cloned()
            .collect();
        found.sort_by_key(|summary| std::cmp::Reverse(summary.id));
        found.dedup_by_key(|summary| summary.id);

        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use transactions::{InMemoryTransactions, Transactions};

    use crate::suite::Workbench;

    struct InMemory(
        InMemoryProjectCatalog,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryProjectCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryProjectCatalog::new(tombstones.clone()),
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
