use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use ideas_core::{CatalogError, IdeaCatalog, IdeaId, IdeaSummary, InTheTrash, ProjectLink};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

type Listed = HashMap<IdeaId, IdeaSummary>;

#[derive(Debug)]
pub struct InMemoryIdeaCatalog {
    tombstones: InMemoryTombstones,
    listed: Arc<RwLock<Listed>>,
}

impl InMemoryIdeaCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            tombstones,
            listed: Arc::default(),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Listed> {
        self.listed.read().expect("idea catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Listed> {
        self.listed.write().expect("idea catalog lock poisoned")
    }

    fn after(
        &self,
        project: &ProjectLink,
        after: Option<IdeaId>,
        at_most: usize,
        taken: impl Fn(&IdeaSummary) -> bool,
    ) -> Vec<IdeaSummary> {
        let mut found: Vec<IdeaSummary> = self
            .read()
            .values()
            .filter(|summary| &summary.project == project)
            .filter(|summary| after.is_none_or(|last| summary.id > last))
            .filter(|summary| taken(summary))
            .cloned()
            .collect();
        found.sort_by_key(|summary| summary.id);
        found.truncate(at_most);

        found
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let listed = self
            .listed
            .read()
            .expect("idea catalog lock poisoned")
            .clone();
        let into_listed = self.listed.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_listed.write().expect("idea catalog lock poisoned") = listed;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl IdeaCatalog for InMemoryIdeaCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &IdeaSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if self
            .tombstones
            .is_laid(
                Some(transaction),
                crate::TOMBSTONE_KIND,
                &summary.id.to_string(),
            )
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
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
        id: &IdeaId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, &id.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;
        self.write().remove(id);

        Ok(())
    }

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<IdeaId>,
        at_most: usize,
        trash: InTheTrash,
    ) -> Result<Vec<IdeaSummary>, CatalogError> {
        Ok(self.after(project, after, at_most, |summary| trash.takes_in(summary)))
    }

    async fn ids_after(
        &self,
        after: Option<IdeaId>,
        at_most: usize,
    ) -> Result<Vec<IdeaId>, CatalogError> {
        let mut found: Vec<IdeaId> = self
            .read()
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(IdeaId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.read().len() as u64)
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<IdeaSummary>, CatalogError> {
        let mut found: Vec<IdeaSummary> = self
            .read()
            .values()
            .filter(|summary| &summary.project == project)
            .cloned()
            .collect();
        found.sort_by_key(|summary| std::cmp::Reverse(summary.id));

        Ok(found)
    }

    async fn count_in_project(
        &self,
        project: &ProjectLink,
        trash: InTheTrash,
    ) -> Result<usize, CatalogError> {
        Ok(self
            .read()
            .values()
            .filter(|summary| &summary.project == project && trash.takes_in(summary))
            .count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use transactions::{InMemoryTransactions, Transactions};

    use crate::suite::Workbench;

    struct InMemory(
        InMemoryIdeaCatalog,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryIdeaCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryIdeaCatalog::new(tombstones.clone()),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
