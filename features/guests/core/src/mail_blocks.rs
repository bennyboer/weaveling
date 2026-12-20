use std::fmt::{self, Display, Formatter};

use async_trait::async_trait;
use email::AddressDigest;
use eventsourcing::Version;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::catalog::CatalogError;
use crate::error::GuestsError;
use crate::guests::GuestsCore;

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

/// Personal data: the digest of each address that blocks every mail from the instance, as the blocks feature told,
/// never the address itself.
/// `mail_blocks` keeps each such block by its id: the address's digest, whether it is active,
/// and the version of the block that told so.
/// `mail_block_tombstones` keeps the id of each block forgotten, and since when.
/// Kept so that an address that blocks mail from the instance is not mailed a guest's own link
/// by whoever holds a link and joins with it.
/// Cleaned up: a block forgotten goes, as the blocks feature forgets it,
/// and leaves a tombstone by its id alone; `forget-old-guests-tombstones` forgets those after a while.
#[async_trait]
pub trait MailBlocks: Send + Sync {
    /// Keeps the block of the address active, as of its version.
    /// A version older than the one kept leaves it as it is, but still tells whose block it is.
    /// A block forgotten already is not kept again.
    async fn remember_blocked(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        address: &AddressDigest,
        version: Version,
    ) -> Result<(), CatalogError>;

    /// Keeps the block lifted, as of its version, even before whose block it is is heard of.
    /// A version older than the one kept changes nothing, and a block forgotten already is not kept again.
    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), CatalogError>;

    /// Lets go of the block, laying a tombstone by its id, so that nothing heard of it later keeps it again.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets at most `at_most` tombstones laid before the time given, the oldest first.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Whether the address blocks every mail from the instance now.
    async fn blocks_mail(&self, address: &AddressDigest) -> Result<bool, CatalogError>;
}

impl GuestsCore {
    /// Keeps that the address blocks every mail from the instance, as the blocks feature told it at a version.
    pub async fn remember_mail_blocked(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        address: &AddressDigest,
        version: Version,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.mail_blocks
                .remember_blocked(transaction, id, address, version)
                .await?;

            Ok(())
        })
    }

    /// Keeps that the block was lifted, as the blocks feature told it at a version.
    pub async fn remember_mail_block_lifted(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.mail_blocks
                .remember_lifted(transaction, id, version)
                .await?;

            Ok(())
        })
    }

    /// Lets go of a block the blocks feature forgot, so nothing heard of it late keeps it again.
    pub async fn forget_mail_block(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.mail_blocks.forget(transaction, id, at).await?;

            Ok(())
        })
    }
}
