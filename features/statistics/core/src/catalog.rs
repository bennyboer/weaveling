use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::link::{ProjectLink, SceneLink};
use crate::word_count::WordCount;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of word counts could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: none.
/// `word_counts` keeps how many words each scene holds, and the scene's prose version they were counted at.
/// `scene_tombstones` keeps only which scenes are gone, and since when.
/// Kept to show how many words a project's scenes hold.
/// Cleaned up: `keep-word-counts` forgets a scene's count once the scene is deleted.
/// It lays a tombstone.
/// A deleted project's scenes are deleted too, so their counts go the same way.
/// `forget-old-statistics-tombstones` forgets old tombstones.
#[async_trait]
pub trait WordCountCatalog: Send + Sync {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        project: &ProjectLink,
        words: u64,
        version: u64,
    ) -> Result<Option<u64>, CatalogError>;

    async fn forget_scene(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<WordCount>, CatalogError>;
}
