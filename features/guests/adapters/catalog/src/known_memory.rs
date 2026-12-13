use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use guests_core::{
    CatalogError, KnownProjectGuestCatalog, KnownProjectGuestId, KnownProjectGuestSummary,
    ProjectLink,
};
use transacting::{Failure, Transaction};

/// The guests each project knows, in memory.
#[derive(Debug, Default)]
pub struct InMemoryKnownProjectGuestCatalog {
    kept: Arc<RwLock<HashMap<KnownProjectGuestId, KnownProjectGuestSummary>>>,
}

impl InMemoryKnownProjectGuestCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, HashMap<KnownProjectGuestId, KnownProjectGuestSummary>> {
        self.kept
            .read()
            .expect("known project guests lock poisoned")
    }

    fn write(
        &self,
    ) -> RwLockWriteGuard<'_, HashMap<KnownProjectGuestId, KnownProjectGuestSummary>> {
        self.kept
            .write()
            .expect("known project guests lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self.read().clone();
        let into = self.kept.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known project guests lock poisoned") = kept;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl KnownProjectGuestCatalog for InMemoryKnownProjectGuestCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &KnownProjectGuestSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().insert(summary.id, summary.clone());

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().remove(known);

        Ok(())
    }

    async fn reachable_in(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<KnownProjectGuestSummary>, CatalogError> {
        let mut reachable: Vec<KnownProjectGuestSummary> = self
            .read()
            .values()
            .filter(|summary| &summary.project == project && summary.reachable)
            .cloned()
            .collect();
        reachable.sort_by_key(|summary| (summary.last_contacted_at, summary.id));

        Ok(reachable)
    }
}
