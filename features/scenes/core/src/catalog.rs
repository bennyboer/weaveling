use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::{ProjectLink, SceneId, SceneTitle};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneSummary {
    pub id: SceneId,
    pub project: ProjectLink,
    pub title: SceneTitle,
    pub opening: String,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of scenes could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: what the author wrote, as each scene's title and opening words.
/// `scene_catalog` keeps each scene's title and opening, and when the opening was told.
/// `scene_tombstones` keeps only what is gone, and since when.
/// Kept so that a project's scenes can be listed.
/// Cleaned up: `catalogue-scene` forgets a scene once it is deleted, and lays a tombstone.
/// `delete-scenes-of-deleted-project` deletes the scenes of a deleted project.
/// `forget-old-scene-tombstones` forgets old tombstones.
#[async_trait]
pub trait SceneCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
    ) -> Result<(), CatalogError>;

    async fn retitle(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        title: &SceneTitle,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Notes the scene's opening as of its prose version, an opening older than the one kept changing nothing.
    async fn note_opening(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        opening: &str,
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    async fn summary_of(&self, id: SceneId) -> Result<Option<SceneSummary>, CatalogError>;

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneSummary>, CatalogError>;
}
