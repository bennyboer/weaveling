use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::GuestId;
use readings_core::{CatalogError, GuestReaderCatalog, ReadingCopyId};
use transacting::{Failure, Transaction};

/// Which reading copy each guest may read, in memory.
#[derive(Debug, Default)]
pub struct InMemoryGuestReaderCatalog {
    readers: Arc<RwLock<HashMap<GuestId, ReadingCopyId>>>,
}

impl InMemoryGuestReaderCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, HashMap<GuestId, ReadingCopyId>> {
        self.readers
            .read()
            .expect("guest reader catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, HashMap<GuestId, ReadingCopyId>> {
        self.readers
            .write()
            .expect("guest reader catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let readers = self.read().clone();
        let into_readers = self.readers.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_readers
                .write()
                .expect("guest reader catalog lock poisoned") = readers;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl GuestReaderCatalog for InMemoryGuestReaderCatalog {
    async fn let_read(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().entry(guest.clone()).or_insert(*copy);

        Ok(())
    }

    async fn readable_by(&self, guest: &GuestId) -> Result<Option<ReadingCopyId>, CatalogError> {
        Ok(self.read().get(guest).copied())
    }

    async fn forget_readers_of(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().retain(|_, joined| joined != copy);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryGuestReaderCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryGuestReaderCatalog;

        async fn setup() -> Self {
            Self(
                InMemoryGuestReaderCatalog::new(),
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

    crate::guest_readers_suite::guest_readers_conformance_tests!(InMemory);
}
