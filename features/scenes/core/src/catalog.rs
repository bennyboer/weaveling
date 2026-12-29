use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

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
/// The tombstone of a scene gone, of kind `scene`, is laid in the shared `tombstones` table.
/// Each scene is marked while it lies in the trash, so the list leaves it out.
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

    /// Notes whether the scene lies in the trash as of its version, a note older than the one kept changing nothing.
    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// The summary of a scene kept and not in the trash.
    async fn summary_of(&self, id: SceneId) -> Result<Option<SceneSummary>, CatalogError>;

    /// The project's scenes kept and not in the trash, in the order of their ids.
    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneSummary>, CatalogError>;
}
