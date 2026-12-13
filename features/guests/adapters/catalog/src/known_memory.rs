use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use guests_core::{
    CatalogError, KnownProjectGuestCatalog, KnownProjectGuestId, KnownProjectGuestSummary,
    ProjectLink,
};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

#[derive(Debug, Clone, Default)]
struct Known {
    kept: HashMap<KnownProjectGuestId, KnownProjectGuestSummary>,
    /// The known guests forgotten, and when their tombstones were laid.
    forgotten: HashMap<KnownProjectGuestId, OffsetDateTime>,
}

/// The guests each project knows, in memory.
#[derive(Debug, Default)]
pub struct InMemoryKnownProjectGuestCatalog {
    known: Arc<RwLock<Known>>,
}

impl InMemoryKnownProjectGuestCatalog {
    pub fn new() -> Self {
        Self::default()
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

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known project guests lock poisoned") = known;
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
        let mut known = self.write();
        if known
            .forgotten
            .get(&summary.id)
            .is_some_and(|forgotten_at| summary.last_contacted_at < *forgotten_at)
        {
            return Ok(());
        }
        if known
            .kept
            .get(&summary.id)
            .is_none_or(|kept| kept.version < summary.version)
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
        let mut held = self.write();
        held.kept.remove(known);
        held.forgotten.insert(*known, at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut held = self.write();
        let mut due: Vec<(OffsetDateTime, KnownProjectGuestId)> = held
            .forgotten
            .iter()
            .filter(|(_, laid_at)| **laid_at < before)
            .map(|(known, laid_at)| (*laid_at, *known))
            .collect();
        due.sort();
        due.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, known) in &due {
            held.forgotten.remove(known);
        }

        Ok(u64::try_from(due.len()).unwrap_or(u64::MAX))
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
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::known_suite::Workbench;

    struct InMemory(InMemoryKnownProjectGuestCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownProjectGuestCatalog;

        async fn setup() -> Self {
            Self(
                InMemoryKnownProjectGuestCatalog::new(),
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

    crate::known_suite::known_conformance_tests!(InMemory);
}
