use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::{CatalogError, GuestNameCatalog};
use transacting::{Failure, Transaction};

/// The names guests go by, each at the version of the guest it was told at, in memory.
#[derive(Debug, Default)]
pub struct InMemoryGuestNameCatalog {
    names: Arc<RwLock<HashMap<GuestId, (String, u64)>>>,
}

impl InMemoryGuestNameCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, HashMap<GuestId, (String, u64)>> {
        self.names.read().expect("guest names lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, HashMap<GuestId, (String, u64)>> {
        self.names.write().expect("guest names lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let names = self.read().clone();
        let into = self.names.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("guest names lock poisoned") = names;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl GuestNameCatalog for InMemoryGuestNameCatalog {
    async fn named(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut names = self.write();
        if names.get(guest).is_none_or(|(_, known)| *known < version) {
            names.insert(guest.clone(), (name.to_owned(), version));
        }

        Ok(())
    }

    async fn names_of(&self, guests: &[GuestId]) -> Result<HashMap<GuestId, String>, CatalogError> {
        let names = self.read();

        Ok(guests
            .iter()
            .filter_map(|guest| {
                names
                    .get(guest)
                    .map(|(name, _)| (guest.clone(), name.clone()))
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryGuestNameCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryGuestNameCatalog;

        async fn setup() -> Self {
            Self(InMemoryGuestNameCatalog::new(), InMemoryTransactions::new())
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::guest_names_suite::guest_names_conformance_tests!(InMemory);
}
