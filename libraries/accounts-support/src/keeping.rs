use std::collections::HashSet;

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use speech::Language;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::AccountsError;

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

    /// Those of the accounts asked for that were deleted, while their tombstones are kept.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<HashSet<AccountId>, AccountsError>;

    /// Forgets the tombstones laid before a time, the oldest first.
    /// It forgets no more than `at_most`, and answers how many it forgot.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountsError>;
}
