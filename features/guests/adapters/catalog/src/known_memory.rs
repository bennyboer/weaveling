use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use guests_core::{
    CatalogError, KnownProjectGuestCatalog, KnownProjectGuestId, KnownProjectGuestSummary,
    ProjectLink,
};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Default)]
struct Known {
    kept: HashMap<KnownProjectGuestId, KnownProjectGuestSummary>,
}

/// The guests each project knows, in memory, with a tombstone for each one forgotten among the feature's tombstones.
#[derive(Debug)]
pub struct InMemoryKnownProjectGuestCatalog {
    known: Arc<RwLock<Known>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownProjectGuestCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            known: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Known> {
        self.known
            .read()
            .expect("known project guests lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Known> {
        self.known
            .write()
            .expect("known project guests lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let known = self.read().clone();
        let into = self.known.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known project guests lock poisoned") = known;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl KnownProjectGuestCatalog for InMemoryKnownProjectGuestCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &KnownProjectGuestSummary,
    ) -> Result<(), CatalogError> {
        let forgotten_at = self
            .tombstones
            .laid_at(
                Some(transaction),
                crate::tombstone_kinds::KNOWN_PROJECT_GUEST,
                &summary.id.to_string(),
            )
            .await
            .map_err(CatalogError::backend)?;
        if forgotten_at.is_some_and(|forgotten_at| summary.last_contacted_at < forgotten_at) {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let mut known = self.write();
        if known
            .kept
            .get(&summary.id)
            .is_none_or(|kept| kept.version <= summary.version)
        {
            known.kept.insert(summary.id, summary.clone());
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().kept.remove(known);

        self.tombstones
            .lay_again(
                transaction,
                crate::tombstone_kinds::KNOWN_PROJECT_GUEST,
                &known.to_string(),
                at,
            )
            .await
            .map_err(CatalogError::backend)
    }

    async fn guestless_contacted_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<KnownProjectGuestId>, CatalogError> {
        let mut due: Vec<(OffsetDateTime, KnownProjectGuestId)> = self
            .read()
            .kept
            .values()
            .filter(|summary| !summary.with_guests && summary.last_contacted_at < before)
            .map(|summary| (summary.last_contacted_at, summary.id))
            .collect();
        due.sort();
        due.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));

        Ok(due.into_iter().map(|(_, known)| known).collect())
    }

    async fn reachable_in(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<KnownProjectGuestSummary>, CatalogError> {
        let mut reachable: Vec<KnownProjectGuestSummary> = self
            .read()
            .kept
            .values()
            .filter(|summary| &summary.project == project && summary.reachable)
            .cloned()
            .collect();
        reachable.sort_by_key(|summary| (summary.last_contacted_at, summary.id));

        Ok(reachable)
    }

    async fn ids_after(
        &self,
        after: Option<KnownProjectGuestId>,
        at_most: usize,
    ) -> Result<Vec<KnownProjectGuestId>, CatalogError> {
        let mut found: Vec<KnownProjectGuestId> = self
            .read()
            .kept
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(KnownProjectGuestId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.read().kept.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::known_suite::Workbench;

    struct InMemory(
        InMemoryKnownProjectGuestCatalog,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownProjectGuestCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownProjectGuestCatalog::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn catalog(&self) -> &Self::Catalog {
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

    crate::known_suite::known_conformance_tests!(InMemory);
}
