mod hearing;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use hearing::{HearsAccountNames, KeepsAccountNames};
pub use memory::InMemoryAccountPeople;

#[cfg(feature = "postgres")]
pub use postgres::PostgresAccountPeople;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteAccountPeople;

use std::collections::HashMap;
use std::error::Error;

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use speech::Language;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

// TODO A1c: readings, feedback and guests move onto the parts, and these names go.
pub type AccountNameError = AccountsError;
pub type InMemoryAccountNames = InMemoryAccountPeople;
#[cfg(feature = "postgres")]
pub type PostgresAccountNames = PostgresAccountPeople;
#[cfg(feature = "sqlite")]
pub type SqliteAccountNames = SqliteAccountPeople;

#[derive(Debug, Error)]
pub enum AccountsError {
    #[error("what is kept of the accounts could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
    #[error("what is kept of the accounts cannot be read: {0}")]
    Unreadable(String),
}

/// A moment as the microseconds since the Unix epoch, as the tombstones keep it.
#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn in_microseconds(at: OffsetDateTime) -> i64 {
    i64::try_from(at.unix_timestamp_nanos() / 1_000).expect("a moment fits a signed 64-bit column")
}

impl AccountsError {
    /// What is kept could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// An account with the name it signed up with and the address it is reached at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub account: AccountId,
    pub name: String,
    pub email: EmailAddress,
}

/// What a feature keeps of the accounts, as it heard it from them, and how it is forgotten.
///
/// Each part is a column of one row per account: the name, the address and the language.
/// A feature fills only the parts it reads; the others stay empty.
/// A deleted account's row is forgotten, and a tombstone is laid for it.
/// So nothing heard of that account later is kept again.
/// Personal data: `account_people` keeps names, addresses and languages.
/// `account_tombstones` keeps only ids and times.
/// Cleaned up: each feature's listener of the accounts forgets an account once it is deleted.
/// Each feature's tombstones chore calls `forget_tombstones_laid_before` later.
#[async_trait]
pub trait KnownAccounts: Send + Sync {
    /// Keeps the name an account signed up with, unless the account is forgotten.
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), AccountsError>;

    /// Keeps the address an account is reached at, unless the account is forgotten.
    /// An address belongs to one account at a time, so another account kept with it loses it.
    async fn remember_address(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        address: &EmailAddress,
    ) -> Result<(), AccountsError>;

    /// Keeps the language an account speaks as of a version of it,
    /// unless a newer one is kept already or the account is forgotten.
    async fn remember_language(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        language: Language,
        version: Version,
    ) -> Result<(), AccountsError>;

    /// Forgets everything kept of a deleted account, and lays a tombstone at the time it was deleted.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), AccountsError>;

    /// Forgets the tombstones laid before a time, the oldest first.
    /// It forgets no more than `at_most`, and answers how many it forgot.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountsError>;
}

/// The names accounts signed up with.
#[async_trait]
pub trait AccountNames: Send + Sync {
    /// The names of those accounts whose name is kept.
    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountsError>;
}

/// The addresses accounts are reached at.
#[async_trait]
pub trait AccountAddresses: Send + Sync {
    /// The address of an account, if one is kept.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn address_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<EmailAddress>, AccountsError>;

    /// The account an address belongs to, if one is kept with it.
    async fn account_at(
        &self,
        within: Option<&mut Transaction>,
        address: &EmailAddress,
    ) -> Result<Option<AccountId>, AccountsError>;
}

/// The languages accounts speak.
#[async_trait]
pub trait AccountLanguages: Send + Sync {
    /// The language an account speaks, if one is kept.
    async fn language_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<Language>, AccountsError>;
}

/// The names and addresses of accounts together, for a feature that needs both.
#[async_trait]
pub trait AccountPeople: AccountNames + AccountAddresses {
    /// Those accounts asked for whose name and address are both kept, ordered by account.
    async fn people(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<Vec<Person>, AccountsError>;
}

// TODO A1c: readings, feedback and guests ask for `KnownAccounts` and `AccountNames`, and this goes.
#[async_trait]
pub trait AccountNameCatalog: Send + Sync {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), AccountsError>;

    async fn forget_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), AccountsError>;

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountsError>;

    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountsError>;

    async fn name_of(&self, account: &AccountId) -> Result<Option<String>, AccountsError> {
        Ok(
            AccountNameCatalog::names_of(self, std::slice::from_ref(account))
                .await?
                .remove(account),
        )
    }
}

#[async_trait]
impl<T: KnownAccounts + AccountNames> AccountNameCatalog for T {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), AccountsError> {
        KnownAccounts::remember_name(self, transaction, account, name).await
    }

    async fn forget_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), AccountsError> {
        KnownAccounts::forget(self, transaction, account, at).await
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountsError> {
        KnownAccounts::forget_tombstones_laid_before(self, transaction, before, at_most).await
    }

    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountsError> {
        AccountNames::names_of(self, accounts).await
    }
}
