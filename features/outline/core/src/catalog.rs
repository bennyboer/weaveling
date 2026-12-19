use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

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
/// The tombstone tables keep only what is gone, and since when.
/// Kept to find an outline by its project, and the outlines that hold something.
/// Cleaned up: `catalogue-outline` forgets an outline once it is discarded.
/// `index-attachments` then forgets what it held.
/// `discard-outlines-of-deleted-project` discards the outline of a deleted project.
/// `forget-old-outline-tombstones` forgets old tombstones.
/// The index versions are not cleaned up yet.
// TODO D2: forget an outline's index version 90 days after it is discarded
#[async_trait]
pub trait OutlineCatalog: Send + Sync {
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

    async fn holds(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        version: u64,
        attachments: &[Attachment],
    ) -> Result<(), CatalogError>;

    async fn outlines_holding(
        &self,
        attachment: &Attachment,
    ) -> Result<Vec<OutlineId>, CatalogError>;

    async fn lay_tombstone(
        &self,
        transaction: &mut Transaction,
        attachment: &Attachment,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    async fn held_though_tombstoned(
        &self,
        outline: OutlineId,
    ) -> Result<Vec<Attachment>, CatalogError>;

    async fn lay_project_tombstone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn has_project_tombstone(&self, project: &ProjectLink) -> Result<bool, CatalogError>;

    async fn has_project_tombstone_within(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError>;
}

impl OutlineSummary {
    pub fn of(id: OutlineId, outline: &Outline) -> Self {
        Self {
            id,
            project: outline.project().clone(),
        }
    }
}
