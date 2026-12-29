use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use speech::Language;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

use crate::{
    AccountAddresses, AccountLanguages, AccountNames, AccountPeople, AccountsError, KnownAccounts,
    Person,
};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Default)]
struct Row {
    name: Option<String>,
    email: Option<EmailAddress>,
    language: Option<(Language, Version)>,
}

#[derive(Debug, Clone, Default)]
struct Kept {
    rows: HashMap<AccountId, Row>,
}

impl Kept {
    /// The row of an account, begun if there is none.
    fn row_of(&mut self, account: &AccountId) -> &mut Row {
        self.rows.entry(account.clone()).or_default()
    }
}

/// What a feature keeps of the accounts, in memory.
/// What a transaction wrote is undone when it rolls back.
#[derive(Debug)]
pub struct InMemoryAccountPeople {
    kept: Arc<RwLock<Kept>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryAccountPeople {
    /// Keeps the accounts in memory, and lays their tombstones among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            kept: Arc::default(),
            tombstones,
        }
    }

    async fn is_forgotten(&self, account: &AccountId) -> Result<bool, AccountsError> {
        self.tombstones
            .is_laid(None, crate::TOMBSTONE_KIND, account.as_str())
            .await
            .map_err(AccountsError::backend)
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

        transactions::memory::undo_on_rollback(transaction, move || {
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
        if self.is_forgotten(account).await? {
            return Ok(());
        }

        self.write().row_of(account).name = Some(name.to_owned());

        Ok(())
    }

    async fn remember_address(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        address: &EmailAddress,
    ) -> Result<(), AccountsError> {
        self.undo_on_rollback(transaction)?;
        if self.is_forgotten(account).await? {
            return Ok(());
        }

        let mut kept = self.write();
        for (other, row) in &mut kept.rows {
            if other != account && row.email.as_ref() == Some(address) {
                row.email = None;
            }
        }
        kept.row_of(account).email = Some(address.clone());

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
        if self.is_forgotten(account).await? {
            return Ok(());
        }

        let mut kept = self.write();
        let row = kept.row_of(account);
        if row.language.is_none_or(|(_, kept)| kept < version) {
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
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, account.as_str(), at)
            .await
            .map_err(AccountsError::backend)?;
        self.write().rows.remove(account);

        Ok(())
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<HashSet<AccountId>, AccountsError> {
        let asked: Vec<&str> = accounts.iter().map(AccountId::as_str).collect();

        Ok(self
            .tombstones
            .laid_among(within, crate::TOMBSTONE_KIND, &asked)
            .await
            .map_err(AccountsError::backend)?
            .into_iter()
            .map(AccountId::from)
            .collect())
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
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(
        InMemoryAccountPeople,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryAccountPeople;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryAccountPeople::new(tombstones.clone()),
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
