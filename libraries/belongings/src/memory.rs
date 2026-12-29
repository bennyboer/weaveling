use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::{Transaction, memory};

use crate::{Belongings, BelongingsError};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Default)]
struct Kept {
    owners: HashMap<(String, String, String), String>,
}

#[derive(Debug)]
pub struct InMemoryBelongings {
    kept: Arc<Mutex<Kept>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryBelongings {
    /// Keeps what belongs where in memory, and lays the tombstones among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: Arc::default(),
            tombstones,
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().expect("belongings lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), BelongingsError> {
        let before = self.kept().clone();
        let into = self.kept.clone();

        memory::undo_on_rollback(transaction, move || {
            *into.lock().expect("belongings lock poisoned") = before;
        })
        .map_err(|failure| BelongingsError::Backend(Box::new(failure)))
    }
}

#[async_trait]
impl Belongings for InMemoryBelongings {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        owner_kind: &str,
        owner: &str,
    ) -> Result<(), BelongingsError> {
        self.undo_on_rollback(transaction)?;
        if self
            .tombstones
            .is_laid(None, kind, id)
            .await
            .map_err(|failure| BelongingsError::Backend(Box::new(failure)))?
        {
            return Ok(());
        }
        self.kept().owners.insert(
            (kind.to_owned(), id.to_owned(), owner_kind.to_owned()),
            owner.to_owned(),
        );

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), BelongingsError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(transaction, kind, id, at)
            .await
            .map_err(|failure| BelongingsError::Backend(Box::new(failure)))?;
        self.kept()
            .owners
            .retain(|(held_kind, held_id, _), _| held_kind != kind || held_id != id);

        Ok(())
    }

    async fn owner_of(
        &self,
        kind: &str,
        id: &str,
        owner_kind: &str,
    ) -> Result<Option<String>, BelongingsError> {
        Ok(self
            .kept()
            .owners
            .get(&(kind.to_owned(), id.to_owned(), owner_kind.to_owned()))
            .cloned())
    }
}

#[cfg(test)]
mod tests {
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;

    use crate::suite::Workbench;

    struct InMemory(InMemoryBelongings, InMemoryTombstones, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryBelongings;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryBelongings::new(tombstones.clone()),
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
