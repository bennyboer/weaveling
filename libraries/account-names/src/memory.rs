use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::AccountId;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::{AccountNameCatalog, AccountNameError};

#[derive(Debug, Clone, Default)]
struct Names {
    kept: HashMap<AccountId, String>,
    tombstones: HashMap<AccountId, OffsetDateTime>,
}

/// The names of the accounts, kept in memory.
/// What a transaction wrote is undone when it rolls back.
#[derive(Debug, Default)]
pub struct InMemoryAccountNames {
    names: Arc<RwLock<Names>>,
}

impl InMemoryAccountNames {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Names> {
        self.names.read().expect("account names lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Names> {
        self.names.write().expect("account names lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), AccountNameError> {
        let names = self.read().clone();
        let into_names = self.names.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_names.write().expect("account names lock poisoned") = names;
        })
        .map_err(AccountNameError::backend)
    }
}

#[async_trait]
impl AccountNameCatalog for InMemoryAccountNames {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), AccountNameError> {
        self.undo_on_rollback(transaction)?;
        let mut names = self.write();

        if !names.tombstones.contains_key(account) {
            names.kept.insert(account.clone(), name.to_owned());
        }

        Ok(())
    }

    async fn forget_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), AccountNameError> {
        self.undo_on_rollback(transaction)?;
        let mut names = self.write();

        names.kept.remove(account);
        names.tombstones.entry(account.clone()).or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountNameError> {
        self.undo_on_rollback(transaction)?;
        let mut names = self.write();

        let oldest: BTreeMap<(OffsetDateTime, String), AccountId> = names
            .tombstones
            .iter()
            .filter(|(_, laid)| **laid < before)
            .map(|(account, laid)| ((*laid, account.to_string()), account.clone()))
            .collect();
        let forgotten: Vec<AccountId> = oldest
            .into_values()
            .take(usize::try_from(at_most).unwrap_or(usize::MAX))
            .collect();
        for account in &forgotten {
            names.tombstones.remove(account);
        }

        Ok(forgotten.len() as u64)
    }

    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountNameError> {
        let names = self.read();

        Ok(accounts
            .iter()
            .filter_map(|account| {
                names
                    .kept
                    .get(account)
                    .map(|name| (account.clone(), name.clone()))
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

    struct InMemory(InMemoryAccountNames, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryAccountNames;

        async fn setup() -> Self {
            Self(InMemoryAccountNames::new(), InMemoryTransactions::new())
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
