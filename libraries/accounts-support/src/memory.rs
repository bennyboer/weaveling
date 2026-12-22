use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use speech::Language;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::{
    AccountAddresses, AccountLanguages, AccountNames, AccountPeople, AccountsError, KnownAccounts,
    Person,
};

#[derive(Debug, Clone, Default)]
struct Row {
    name: Option<String>,
    email: Option<EmailAddress>,
    language: Option<(Language, Version)>,
}

#[derive(Debug, Clone, Default)]
struct Kept {
    rows: HashMap<AccountId, Row>,
    tombstones: HashMap<AccountId, OffsetDateTime>,
}

impl Kept {
    /// The row of an account still known, begun if there is none; none for a forgotten account.
    fn row_of(&mut self, account: &AccountId) -> Option<&mut Row> {
        if self.tombstones.contains_key(account) {
            return None;
        }

        Some(self.rows.entry(account.clone()).or_default())
    }
}

/// What a feature keeps of the accounts, in memory.
/// What a transaction wrote is undone when it rolls back.
#[derive(Debug, Default)]
pub struct InMemoryAccountPeople {
    kept: Arc<RwLock<Kept>>,
}

impl InMemoryAccountPeople {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Kept> {
        self.kept.read().expect("account people lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Kept> {
        self.kept.write().expect("account people lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), AccountsError> {
        let kept = self.read().clone();
        let into_kept = self.kept.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_kept.write().expect("account people lock poisoned") = kept;
        })
        .map_err(AccountsError::backend)
    }
}

#[async_trait]
impl KnownAccounts for InMemoryAccountPeople {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), AccountsError> {
        self.undo_on_rollback(transaction)?;

        if let Some(row) = self.write().row_of(account) {
            row.name = Some(name.to_owned());
        }

        Ok(())
    }

    async fn remember_address(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        address: &EmailAddress,
    ) -> Result<(), AccountsError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        if kept.tombstones.contains_key(account) {
            return Ok(());
        }

        for (other, row) in &mut kept.rows {
            if other != account && row.email.as_ref() == Some(address) {
                row.email = None;
            }
        }
        if let Some(row) = kept.row_of(account) {
            row.email = Some(address.clone());
        }

        Ok(())
    }

    async fn remember_language(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        language: Language,
        version: Version,
    ) -> Result<(), AccountsError> {
        self.undo_on_rollback(transaction)?;

        if let Some(row) = self.write().row_of(account)
            && row.language.is_none_or(|(_, kept)| kept < version)
        {
            row.language = Some((language, version));
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), AccountsError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();

        kept.rows.remove(account);
        kept.tombstones.entry(account.clone()).or_insert(at);

        Ok(())
    }

    async fn deleted_among(
        &self,
        _within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<HashSet<AccountId>, AccountsError> {
        let kept = self.read();

        Ok(accounts
            .iter()
            .filter(|account| kept.tombstones.contains_key(*account))
            .cloned()
            .collect())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountsError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();

        let oldest: BTreeMap<(OffsetDateTime, String), AccountId> = kept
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
            kept.tombstones.remove(account);
        }

        Ok(forgotten.len() as u64)
    }
}

#[async_trait]
impl AccountNames for InMemoryAccountPeople {
    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountsError> {
        let kept = self.read();

        Ok(accounts
            .iter()
            .filter_map(|account| {
                let name = kept.rows.get(account)?.name.clone()?;

                Some((account.clone(), name))
            })
            .collect())
    }
}

#[async_trait]
impl AccountAddresses for InMemoryAccountPeople {
    async fn address_of(
        &self,
        _within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<EmailAddress>, AccountsError> {
        Ok(self
            .read()
            .rows
            .get(account)
            .and_then(|row| row.email.clone()))
    }

    async fn account_at(
        &self,
        _within: Option<&mut Transaction>,
        address: &EmailAddress,
    ) -> Result<Option<AccountId>, AccountsError> {
        Ok(self
            .read()
            .rows
            .iter()
            .find(|(_, row)| row.email.as_ref() == Some(address))
            .map(|(account, _)| account.clone()))
    }
}

#[async_trait]
impl AccountLanguages for InMemoryAccountPeople {
    async fn language_of(
        &self,
        _within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<Language>, AccountsError> {
        Ok(self
            .read()
            .rows
            .get(account)
            .and_then(|row| row.language)
            .map(|(language, _)| language))
    }
}

#[async_trait]
impl AccountPeople for InMemoryAccountPeople {
    async fn people(
        &self,
        _within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<Vec<Person>, AccountsError> {
        let kept = self.read();
        let mut people: Vec<Person> = accounts
            .iter()
            .filter_map(|account| {
                let row = kept.rows.get(account)?;

                Some(Person {
                    account: account.clone(),
                    name: row.name.clone()?,
                    email: row.email.clone()?,
                })
            })
            .collect();
        people.sort_by(|one, other| one.account.as_str().cmp(other.account.as_str()));
        people.dedup_by(|one, other| one.account == other.account);

        Ok(people)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryAccountPeople, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryAccountPeople;

        async fn setup() -> Self {
            Self(InMemoryAccountPeople::new(), InMemoryTransactions::new())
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
