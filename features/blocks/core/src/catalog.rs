use std::error::Error;

use async_trait::async_trait;
use email::AddressDigest;
use eventsourcing::AccountId;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::block::{BlockedBy, BlockedFrom, BlockedSubject};
use crate::id::BlockId;

/// An active block: who keeps what out of what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSummary {
    pub id: BlockId,
    pub by: BlockedBy,
    pub subject: BlockedSubject,
    pub from: BlockedFrom,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of blocks could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: who blocks, an account's id or an address's digest, beside what they keep out.
/// `blocks` keeps each active block, to list someone's blocks and to find whether one holds.
/// Cleaned up: a block lifted or forgotten leaves `blocks` at once.
#[async_trait]
pub trait BlockCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &BlockSummary,
    ) -> Result<(), CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), CatalogError>;

    /// The active blocks of whoever blocks, the oldest first.
    async fn of(
        &self,
        within: Option<&mut Transaction>,
        by: &BlockedBy,
    ) -> Result<Vec<BlockSummary>, CatalogError>;

    /// At most `at_most` active blocks of whoever blocks, by their ids, after the one given.
    async fn of_after(
        &self,
        by: &BlockedBy,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Result<Vec<BlockSummary>, CatalogError>;

    /// At most `at_most` active blocks keeping the subject out, by their ids, after the one given.
    async fn against_after(
        &self,
        subject: &BlockedSubject,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Result<Vec<BlockSummary>, CatalogError>;
}

/// Personal data: each account's id beside its address's digest, never the address itself.
/// `known_accounts` keeps them, so that whatever an address blocks, while it is an account's,
/// is that account's, shown and lifted where the account finds its blocks.
/// Two accounts are known at one address only while the deletion of one of them is not heard yet,
/// as no two accounts there are hold the same address.
/// A deleted account's tombstone, of the kind `account`, keeps its id and since when,
/// so a sign-up heard late does not remember it again.
/// Cleaned up: an account's address is forgotten when it is deleted, leaving a tombstone;
/// `forget-old-blocks-tombstones` forgets those once no message about the account can arrive.
#[async_trait]
pub trait KnownAccounts: Send + Sync {
    /// Remembers the digest of an account's address, even one another account is known at;
    /// an account remembered already keeps the one it had, and one forgotten is not remembered again.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        address: &AddressDigest,
    ) -> Result<(), CatalogError>;

    /// Forgets an account's address, leaving a tombstone laid at `at`.
    /// Tells the address forgotten, if the account was known at one.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<Option<AddressDigest>, CatalogError>;

    /// The account whose address the digest is, if it is the only one known there.
    async fn account_at(
        &self,
        within: Option<&mut Transaction>,
        address: &AddressDigest,
    ) -> Result<Option<AccountId>, CatalogError>;
}
