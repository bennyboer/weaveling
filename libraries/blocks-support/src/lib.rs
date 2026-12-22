mod hearing;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod columns;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use hearing::{HearsBlocks, KeepsBlocks};
pub use memory::InMemoryKnownBlocks;

#[cfg(feature = "postgres")]
pub use postgres::PostgresKnownBlocks;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteKnownBlocks;

use std::error::Error;
use std::fmt::{self, Display, Formatter};

use async_trait::async_trait;
use email::AddressDigest;
use eventsourcing::{AccountId, Version};
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

#[derive(Debug, Error)]
pub enum KnownBlocksError {
    #[error("the blocks kept could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl KnownBlocksError {
    /// The blocks kept could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// A block, as the blocks feature names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlockLink(String);

impl BlockLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for BlockLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for BlockLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

/// Who blocks: an account, or an address by its digest.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BlockedBy {
    Account(AccountId),
    Address(AddressDigest),
}

/// What is blocked: a project, by its id, or the instance as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BlockedSubject {
    Project(String),
    Instance,
}

/// What it is blocked from.
/// Inviting covers both an invitation into a project and whatever the project shares;
/// mailing covers every mail someone did not ask for themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockedFrom {
    Inviting,
    Mailing,
}

/// A block as the blocks feature told it: who blocks what from what.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Block {
    pub by: BlockedBy,
    pub subject: BlockedSubject,
    pub from: BlockedFrom,
}

/// A copy of the blocks, as a feature heard them from the blocks feature.
///
/// Personal data: who blocks what from what, as the blocks feature told: an account's id,
/// or an address's digest, never the address.
/// `kept_blocks` keeps each block by its id: who blocks what from what, whether it is active,
/// and the version of the block that told so.
/// `kept_block_tombstones` keeps the id of each block forgotten, and since when.
/// Kept so that the feature keeps from whoever blocks it what they blocked.
/// Cleaned up: a block forgotten goes, as the blocks feature forgets it with the account
/// or the project, and leaves a tombstone by its id alone.
/// Each feature's listener of the blocks lets it go, named like `notifications-remember-blocks`.
/// Each feature's tombstones chore calls `forget_tombstones_laid_before` later,
/// named like `forget-old-notification-tombstones`.
#[async_trait]
pub trait KnownBlocks: Send + Sync {
    /// Keeps the block active, as of its version.
    /// A version older than the one kept leaves it as it is, but still tells what the block is.
    /// A block forgotten already is not kept again.
    async fn remember_blocked(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        block: &Block,
        version: Version,
    ) -> Result<(), KnownBlocksError>;

    /// Keeps the block lifted, as of its version, even before what it blocks is heard of.
    /// A version older than the one kept changes nothing, and a block forgotten already is not kept again.
    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), KnownBlocksError>;

    /// Lets go of the block, laying a tombstone by its id,
    /// so that nothing heard of it later keeps it again.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), KnownBlocksError>;

    /// Forgets at most `at_most` tombstones laid before the time given, the oldest first.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, KnownBlocksError>;

    /// Whether such a block is active now.
    /// It is read in the transaction given, if any, so it sees what that transaction wrote.
    async fn is_blocked(
        &self,
        within: Option<&mut Transaction>,
        block: &Block,
    ) -> Result<bool, KnownBlocksError>;
}
