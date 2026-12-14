use std::collections::HashMap;
use std::error::Error;

use async_trait::async_trait;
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

/// Personal data: who blocks, an account's id or an address's digest, beside what they keep out.
/// Kept to list someone's blocks, and to find whether one holds.
/// Cleaned up: a block lifted or forgotten is forgotten here at once.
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
    async fn of(&self, by: &BlockedBy) -> Result<Vec<BlockSummary>, CatalogError>;
}

/// Personal data: none. Each project's name, and since when it is deleted.
/// Kept to block only a project there is, and to name it in the list.
/// Cleaned up: a deleted project leaves only a tombstone.
// TODO G13b2: heard from the projects' messages, the tombstones forgotten after a while
#[async_trait]
pub trait KnownProjects: Send + Sync {
    /// Remembers a project by its name as of `at`, a name older than the one kept changing nothing.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        name: &str,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets a deleted project, leaving a tombstone, so a name heard late does not bring it back.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// The project's name, while it is known and not deleted.
    async fn named(&self, project: &ProjectLink) -> Result<Option<String>, CatalogError>;

    /// The names of those projects that are known and not deleted, asked for all at once.
    async fn names_of(
        &self,
        projects: &[ProjectLink],
    ) -> Result<HashMap<ProjectLink, String>, CatalogError>;
}
