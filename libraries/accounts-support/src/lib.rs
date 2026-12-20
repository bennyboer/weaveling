mod hearing;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use hearing::{HearsAccountNames, KeepsAccountNames};
pub use memory::InMemoryAccountNames;

#[cfg(feature = "postgres")]
pub use postgres::PostgresAccountNames;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteAccountNames;

use std::collections::HashMap;
use std::error::Error;

use async_trait::async_trait;
use eventsourcing::AccountId;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

#[derive(Debug, Error)]
pub enum AccountNameError {
    #[error("the names of the accounts could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

/// A moment as the microseconds since the Unix epoch, as the tombstones keep it.
#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn in_microseconds(at: OffsetDateTime) -> i64 {
    i64::try_from(at.unix_timestamp_nanos() / 1_000).expect("a moment fits a signed 64-bit column")
}

impl AccountNameError {
    /// The names could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// The names accounts signed up with, as a feature heard them from the accounts.
///
/// A deleted account's name is forgotten, and a tombstone is laid for it.
/// So a sign-up that arrives late does not bring the name back.
/// Personal data: `account_names` keeps the name each account signed up with.
/// `account_name_tombstones` keeps only ids and times.
/// Kept so that a feature can name an account without asking the accounts feature.
/// Cleaned up: each feature's listener of the accounts forgets a name once its account is deleted.
/// It is named like `feedback-remember-account-names`.
/// Each feature's tombstones chore calls `forget_tombstones_laid_before` later.
/// It is named like `forget-old-feedback-tombstones`.
#[async_trait]
pub trait AccountNameCatalog: Send + Sync {
    /// Keeps the name an account signed up with, unless the account is deleted.
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), AccountNameError>;

    /// Forgets a deleted account's name.
    /// It lays a tombstone, so a late sign-up does not bring the name back.
    async fn forget_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), AccountNameError>;

    /// Forgets the tombstones laid before a time, the oldest first.
    /// It forgets no more than `at_most`, and answers how many it forgot.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountNameError>;

    /// The names of those accounts whose name is kept.
    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountNameError>;

    /// The name the account signed up with; none if it is not kept.
    async fn name_of(&self, account: &AccountId) -> Result<Option<String>, AccountNameError> {
        Ok(self
            .names_of(std::slice::from_ref(account))
            .await?
            .remove(account))
    }
}
