use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use assets_core::{CatalogError, GuestReaders, ReadingCopyLink};
use async_trait::async_trait;
use eventsourcing::GuestId;
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

#[derive(Debug, Clone, Default)]
struct Readers {
    joined: HashMap<GuestId, ReadingCopyLink>,
    gone: HashMap<ReadingCopyLink, OffsetDateTime>,
}

/// Which reading copy each guest joined, in memory.
#[derive(Debug, Default)]
pub struct InMemoryGuestReaders {
    readers: Arc<RwLock<Readers>>,
}

impl InMemoryGuestReaders {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Readers> {
        self.readers.read().expect("guest readers lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Readers> {
        self.readers.write().expect("guest readers lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let readers = self.read().clone();
        let into_readers = self.readers.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_readers.write().expect("guest readers lock poisoned") = readers;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl GuestReaders for InMemoryGuestReaders {
    async fn joined(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut readers = self.write();
        if !readers.gone.contains_key(copy) {
            readers
                .joined
                .entry(guest.clone())
                .or_insert_with(|| copy.clone());
        }

        Ok(())
    }

    async fn copy_of(
        &self,
        _transaction: &mut Transaction,
        guest: &GuestId,
    ) -> Result<Option<ReadingCopyLink>, CatalogError> {
        Ok(self.read().joined.get(guest).cloned())
    }

    async fn copy_deleted(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut readers = self.write();
        readers.joined.retain(|_, joined| joined != copy);
        readers.gone.entry(copy.clone()).or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut readers = self.write();
        let mut old: Vec<(OffsetDateTime, ReadingCopyLink)> = readers
            .gone
            .iter()
            .filter(|(_, at)| **at < before)
            .map(|(copy, at)| (*at, copy.clone()))
            .collect();
        old.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.as_str().cmp(b.1.as_str())));
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, copy) in &old {
            readers.gone.remove(copy);
        }

        Ok(old.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::guest_readers_suite::Workbench;

    struct InMemory(InMemoryGuestReaders, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryGuestReaders;

        async fn setup() -> Self {
            Self(InMemoryGuestReaders::new(), InMemoryTransactions::new())
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::guest_readers_conformance_tests!(InMemory);
}
