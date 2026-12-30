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

/// A scene's entry written whole, as its store holds it, with the versions it was read at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneEntry {
    pub id: SceneId,
    pub project: ProjectLink,
    pub title: SceneTitle,
    pub opening: String,
    pub in_the_trash: bool,
    /// The scene's version, which its title and its trashing are told at.
    pub version: u64,
    /// The version of the scene's prose, which its opening is told at.
    pub prose_version: u64,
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

    /// Writes a scene's entry whole, for a rebuild.
    /// Each part kept at a newer version than the one given stays as it is.
    /// A part kept at the same version is written again, so a rebuild mends what went wrong.
    /// A scene whose tombstone is laid is not written.
    async fn rewrite(
        &self,
        transaction: &mut Transaction,
        entry: &SceneEntry,
    ) -> Result<(), CatalogError>;

    /// Forgets a scene whose store holds it no longer, for a rebuild, and lays its tombstone.
    /// Tells the project it was kept under, if it was kept.
    async fn forget_gone(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        at: OffsetDateTime,
    ) -> Result<Option<ProjectLink>, CatalogError>;

    /// The ids of every scene kept, those in the trash too, that come after `after`,
    /// at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, CatalogError>;

    /// How many scenes are kept, those in the trash too.
    async fn count(&self) -> Result<u64, CatalogError>;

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
