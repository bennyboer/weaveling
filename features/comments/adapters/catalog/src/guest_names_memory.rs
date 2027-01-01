use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use comments_core::{CatalogError, KnownGuests};
use eventsourcing::GuestId;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// The names guests go by, each at the version of the guest it was told at, in memory,
/// with a tombstone for each guest forgotten among the feature's own.
#[derive(Debug)]
pub struct InMemoryKnownGuests {
    names: Arc<RwLock<GuestNames>>,
    tombstones: InMemoryTombstones,
}

#[derive(Debug, Default, Clone)]
struct GuestNames {
    kept: HashMap<GuestId, (String, u64)>,
}

impl InMemoryKnownGuests {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            names: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, GuestNames> {
        self.names.read().expect("guest names lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, GuestNames> {
        self.names.write().expect("guest names lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let names = self.read().clone();
        let into = self.names.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("guest names lock poisoned") = names;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl KnownGuests for InMemoryKnownGuests {
    async fn keep_name(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        if self
            .tombstones
            .is_laid(
                Some(transaction),
                crate::tombstone_kinds::GUEST,
                guest.as_str(),
            )
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let mut names = self.write();
        if names
            .kept
            .get(guest)
            .is_none_or(|(_, known)| *known < version)
        {
            names.kept.insert(guest.clone(), (name.to_owned(), version));
        }

        Ok(())
    }

    async fn names_of(&self, guests: &[GuestId]) -> Result<HashMap<GuestId, String>, CatalogError> {
        let names = self.read();

        Ok(guests
            .iter()
            .filter_map(|guest| {
                names
                    .kept
                    .get(guest)
                    .map(|(name, _)| (guest.clone(), name.clone()))
            })
            .collect())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().kept.remove(guest);

        self.tombstones
            .lay(
                transaction,
                crate::tombstone_kinds::GUEST,
                guest.as_str(),
                at,
            )
            .await
            .map_err(CatalogError::backend)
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
        InMemoryKnownGuests,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownGuests;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownGuests::new(tombstones.clone()),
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

    crate::guest_names_suite::guest_names_conformance_tests!(InMemory);
}
