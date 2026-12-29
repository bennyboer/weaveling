use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

use crate::{KnownTrash, KnownTrashError};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Told {
    in_the_trash: bool,
    version: u64,
}

type Heard = HashMap<(String, String), Told>;

/// What a feature heard lies in the trash, in memory, beside the feature's own tombstones.
/// What a transaction wrote is undone when it rolls back.
/// A clone shares the same table, as the stores of one feature share one table.
#[derive(Clone, Debug)]
pub struct InMemoryKnownTrash {
    heard: Arc<RwLock<Heard>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownTrash {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            heard: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Heard> {
        self.heard.read().expect("known trash lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Heard> {
        self.heard.write().expect("known trash lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), KnownTrashError> {
        let heard = self.read().clone();
        let into_heard = self.heard.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_heard.write().expect("known trash lock poisoned") = heard;
        })
        .map_err(KnownTrashError::backend)
    }
}

#[async_trait]
impl KnownTrash for InMemoryKnownTrash {
    async fn note(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        in_the_trash: bool,
        version: u64,
    ) -> Result<bool, KnownTrashError> {
        if self
            .tombstones
            .is_laid(Some(&mut *transaction), kind, id)
            .await
            .map_err(KnownTrashError::backend)?
        {
            return Ok(false);
        }
        self.undo_on_rollback(transaction)?;
        let mut heard = self.write();
        let key = (kind.to_owned(), id.to_owned());
        if heard.get(&key).is_some_and(|told| told.version >= version) {
            return Ok(false);
        }
        heard.insert(
            key,
            Told {
                in_the_trash,
                version,
            },
        );

        Ok(true)
    }

    async fn in_the_trash_among(
        &self,
        _within: Option<&mut Transaction>,
        kind: &str,
        ids: &[&str],
    ) -> Result<HashSet<String>, KnownTrashError> {
        let heard = self.read();

        Ok(ids
            .iter()
            .filter(|id| {
                heard
                    .get(&(kind.to_owned(), (**id).to_owned()))
                    .is_some_and(|told| told.in_the_trash)
            })
            .map(|id| (*id).to_owned())
            .collect())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
    ) -> Result<(), KnownTrashError> {
        self.undo_on_rollback(transaction)?;
        self.write().remove(&(kind.to_owned(), id.to_owned()));

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tombstones::Tombstones;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryKnownTrash, InMemoryTombstones, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryKnownTrash;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownTrash::new(tombstones.clone()),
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
