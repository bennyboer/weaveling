use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::id::OutlineId;
use crate::outline::{Attachment, Outline, ProjectLink};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineSummary {
    pub id: OutlineId,
    pub project: ProjectLink,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of outlines could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: none, only ids.
/// `outline_summaries` keeps which project each outline belongs to.
/// `outline_attachments` keeps which scenes and ideas each outline holds.
/// `outline_index_versions` keeps the version each outline's attachments were read at.
/// `outline_removals` keeps since when each outline remembers a removed section.
/// The tombstones of what is gone, of kinds `outline`, `scene` and `idea`, are laid in the shared `tombstones` table.
/// Kept to find an outline by its project, and the outlines that hold something.
/// Cleaned up: `catalogue-outline` forgets an outline once it is discarded.
/// `index-attachments` then forgets what it held.
/// `discard-outlines-of-deleted-project` discards the outline of a deleted project.
/// `forget-old-outline-tombstones` forgets old tombstones.
/// `forget-ended-outlines` forgets an outline's index version with its events, 90 days after it was discarded.
/// `catalogue-outline` keeps since when an outline remembers a removed section as one is removed;
/// `forget-removed-sections` forgets it with the sections, 30 days after they were removed.
#[async_trait]
pub trait OutlineCatalog: Send + Sync {
    /// Keeps an outline's summary, unless its tombstone is laid.
    /// A summary kept already is written again, so a rebuild mends what went wrong.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &OutlineSummary,
    ) -> Result<(), CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        outline: &OutlineId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<OutlineSummary>, CatalogError>;

    /// The ids of every outline kept, by its summary, what it holds or the version it was indexed at,
    /// that come after `after`, at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<OutlineId>,
        at_most: usize,
    ) -> Result<Vec<OutlineId>, CatalogError>;

    /// How many outlines are kept, by their summary, what they hold or the version they were indexed at.
    async fn count(&self) -> Result<u64, CatalogError>;

    /// Keeps what the outline holds, read at the version given, unless a newer version is kept.
    /// What was read at the version kept is written again, so a rebuild mends what went wrong.
    async fn holds(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        version: u64,
        attachments: &[Attachment],
    ) -> Result<(), CatalogError>;

    async fn outlines_holding(
        &self,
        transaction: &mut Transaction,
        attachment: &Attachment,
    ) -> Result<Vec<OutlineId>, CatalogError>;

    async fn lay_tombstone(
        &self,
        transaction: &mut Transaction,
        attachment: &Attachment,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn held_though_tombstoned(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
    ) -> Result<Vec<Attachment>, CatalogError>;

    /// Keeps since when the outline remembers a removed section, the one removed first,
    /// or forgets it where the outline remembers none.
    async fn removed_since(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        since: Option<OffsetDateTime>,
    ) -> Result<(), CatalogError>;

    /// The outlines that remember a section removed at or before the time given, at most `at_most` of them,
    /// those that remember one removed first coming first.
    async fn removed_by(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<OutlineId>, CatalogError>;

    /// Forgets the version the outline's attachments were read at, as its events are forgotten.
    async fn forget_index_version(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
    ) -> Result<(), CatalogError>;
}

impl OutlineSummary {
    pub fn of(id: OutlineId, outline: &Outline) -> Self {
        Self {
            id,
            project: outline.project().clone(),
        }
    }
}
