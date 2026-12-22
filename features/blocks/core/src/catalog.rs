use std::collections::HashMap;
use std::error::Error;

use async_trait::async_trait;
use email::AddressDigest;
use eventsourcing::{AccountId, Version};
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::block::{BlockedBy, BlockedFrom, BlockedSubject, ProjectLink};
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
/// `lifted_blocks` keeps, by its id alone, since when a block by an address is lifted,
/// to forget it once it has been lifted long enough.
/// Cleaned up: a block lifted or forgotten leaves `blocks` at once; it leaves `lifted_blocks`
/// once it is blocked again or forgotten, `forget-old-lifted-blocks` forgetting it 90 days after it was lifted.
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

    /// Remembers since when a block is lifted; lifted again, it is since then.
    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Lets go of since when a block is lifted, as it is blocked again or forgotten.
    async fn forget_lifted(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), CatalogError>;

    /// At most `at_most` blocks lifted before the time given, those lifted longest ago first.
    async fn lifted_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<BlockId>, CatalogError>;
}

/// Personal data: none. Each project's name as of its version, and since when it is deleted.
/// Kept to block only a project there is, and to name it in the list.
/// Cleaned up: a deleted project leaves only a tombstone, laid when it was deleted.
/// `forget-old-blocks-tombstones` forgets tombstones once no message about the project can arrive.
#[async_trait]
pub trait KnownProjects: Send + Sync {
    /// Remembers a project by its name as of its version, a name older than the one kept changing nothing.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        name: &str,
        version: Version,
    ) -> Result<(), CatalogError>;

    /// Forgets a deleted project's name, leaving a tombstone laid at `at`,
    /// so a name heard late does not bring it back.
    async fn lay_tombstone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets at most `at_most` tombstones laid before `before`, telling how many.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// The project's name, while it is known and not deleted.
    async fn named(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<Option<String>, CatalogError>;

    /// Whether the project was heard deleted, while its tombstone is kept.
    async fn has_tombstone(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError>;

    /// The names of those projects that are known and not deleted, asked for all at once.
    async fn names_of(
        &self,
        projects: &[ProjectLink],
    ) -> Result<HashMap<ProjectLink, String>, CatalogError>;
}

/// Personal data: each account's id beside its address's digest, never the address itself.
/// `known_accounts` keeps them, so that whatever an address blocks, while it is an account's,
/// is that account's, shown and lifted where the account finds its blocks.
/// Two accounts are known at one address only while the deletion of one of them is not heard yet,
/// as no two accounts there are hold the same address.
/// `known_account_tombstones` keeps the id of each account deleted, and since when,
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

    /// Forgets at most `at_most` tombstones laid before `before`, the oldest first, telling how many.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// The account whose address the digest is, if it is the only one known there.
    async fn account_at(
        &self,
        within: Option<&mut Transaction>,
        address: &AddressDigest,
    ) -> Result<Option<AccountId>, CatalogError>;
}
