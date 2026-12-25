use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use blocks_core::{
    AddressDigest, BlockCatalog, BlockId, BlockSummary, BlockedBy, BlockedSubject, CatalogError,
    KnownAccounts,
};
use eventsourcing::AccountId;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transacting::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// The active blocks, and since when each lifted one is lifted, kept in memory.
#[derive(Debug, Default)]
pub struct InMemoryBlockCatalog {
    active: Arc<RwLock<Vec<BlockSummary>>>,
    lifted: Arc<RwLock<HashMap<BlockId, OffsetDateTime>>>,
}

impl InMemoryBlockCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let before = self
            .active
            .read()
            .expect("block catalog lock poisoned")
            .clone();
        let into = self.active.clone();
        let lifted_before = self
            .lifted
            .read()
            .expect("block catalog lock poisoned")
            .clone();
        let into_lifted = self.lifted.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("block catalog lock poisoned") = before;
            *into_lifted.write().expect("block catalog lock poisoned") = lifted_before;
        })
        .map_err(CatalogError::backend)
    }
}

impl InMemoryBlockCatalog {
    /// At most `at_most` of the active blocks that are wanted, by their ids, after the one given.
    fn page(
        &self,
        wanted: impl Fn(&BlockSummary) -> bool,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Vec<BlockSummary> {
        let mut found: Vec<BlockSummary> = self
            .active
            .read()
            .expect("block catalog lock poisoned")
            .iter()
            .filter(|held| wanted(held) && after.is_none_or(|after| &held.id > after))
            .cloned()
            .collect();
        found.sort_by_key(|held| held.id);
        found.truncate(at_most);

        found
    }
}

const ACCOUNT: &str = "account";

/// Each account's address, by its digest, kept in memory.
#[derive(Debug)]
pub struct InMemoryKnownAccounts {
    known: Arc<RwLock<HashMap<AccountId, AddressDigest>>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownAccounts {
    /// Keeps the accounts' addresses in memory, and lays the tombstones of deleted accounts among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            known: Arc::default(),
            tombstones,
        }
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let before = self
            .known
            .read()
            .expect("known accounts lock poisoned")
            .clone();
        let into = self.known.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known accounts lock poisoned") = before;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl KnownAccounts for InMemoryKnownAccounts {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        address: &AddressDigest,
    ) -> Result<(), CatalogError> {
        if self
            .tombstones
            .is_laid(Some(&mut *transaction), ACCOUNT, account.as_str())
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        self.known
            .write()
            .expect("known accounts lock poisoned")
            .entry(account.clone())
            .or_insert_with(|| address.clone());

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<Option<AddressDigest>, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let forgotten = self
            .known
            .write()
            .expect("known accounts lock poisoned")
            .remove(account);
        self.tombstones
            .lay(transaction, ACCOUNT, account.as_str(), at)
            .await
            .map_err(CatalogError::backend)?;

        Ok(forgotten)
    }

    async fn account_at(
        &self,
        _within: Option<&mut Transaction>,
        address: &AddressDigest,
    ) -> Result<Option<AccountId>, CatalogError> {
        let known = self.known.read().expect("known accounts lock poisoned");
        let mut there = known
            .iter()
            .filter(|(_, held)| *held == address)
            .map(|(account, _)| account);

        Ok(match (there.next(), there.next()) {
            (Some(account), None) => Some(account.clone()),
            _ => None,
        })
    }
}

#[async_trait]
impl BlockCatalog for InMemoryBlockCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &BlockSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut active = self.active.write().expect("block catalog lock poisoned");
        if !active.iter().any(|held| held.id == summary.id) {
            active.push(summary.clone());
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.active
            .write()
            .expect("block catalog lock poisoned")
            .retain(|held| &held.id != block);

        Ok(())
    }

    async fn of_after(
        &self,
        by: &BlockedBy,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        Ok(self.page(|held| &held.by == by, after, at_most))
    }

    async fn against_after(
        &self,
        subject: &BlockedSubject,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        Ok(self.page(|held| &held.subject == subject, after, at_most))
    }

    async fn of(
        &self,
        _within: Option<&mut Transaction>,
        by: &BlockedBy,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        Ok(self.page(|held| &held.by == by, None, usize::MAX))
    }

    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.lifted
            .write()
            .expect("block catalog lock poisoned")
            .insert(*block, at);

        Ok(())
    }

    async fn forget_lifted(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.lifted
            .write()
            .expect("block catalog lock poisoned")
            .remove(block);

        Ok(())
    }

    async fn lifted_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<BlockId>, CatalogError> {
        let mut due: Vec<(OffsetDateTime, BlockId)> = self
            .lifted
            .read()
            .expect("block catalog lock poisoned")
            .iter()
            .filter(|(_, at)| **at < before)
            .map(|(block, at)| (*at, *block))
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due.into_iter().map(|(_, block)| block).collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory {
        catalog: InMemoryBlockCatalog,
        accounts: InMemoryKnownAccounts,
        tombstones: InMemoryTombstones,
        transactions: InMemoryTransactions,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryBlockCatalog;
        type Accounts = InMemoryKnownAccounts;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self {
                catalog: InMemoryBlockCatalog::new(),
                accounts: InMemoryKnownAccounts::new(tombstones.clone()),
                tombstones,
                transactions: InMemoryTransactions::new(),
            }
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn accounts(&self) -> &Self::Accounts {
            &self.accounts
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
