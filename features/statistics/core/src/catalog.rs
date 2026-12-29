use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::link::{ProjectLink, SceneLink};
use crate::word_count::{CountToTell, WordCount};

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
/// `known_trash`, of the kind `scene`, keeps whether each scene lies in the trash, and the scene's version that was told at.
/// A scene in the trash has its count kept, but it is not among a project's counts until it is restored.
/// A deleted scene's tombstone, of the kind `scene`, keeps only that it is gone, and since when.
/// Kept to show how many words a project's scenes hold.
/// Cleaned up: `keep-word-counts` forgets a scene's count once the scene is deleted.
/// It lays a tombstone and forgets whether the scene lay in the trash.
/// A deleted project's scenes are deleted too, so their counts go the same way.
/// `forget-old-statistics-tombstones` forgets old tombstones through the feature's `Tombstones`.
#[async_trait]
pub trait WordCountCatalog: Send + Sync {
    /// Keeps a scene's count, unless a newer one is kept or the scene is gone.
    /// Returns the count kept, to be told, and nothing while the scene lies in the trash or once it is gone.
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

    /// Notes whether a scene lies in the trash, as told at the scene's version.
    /// What was told at an older version than the last changes nothing, so a late message cannot undo a newer one.
    /// Does nothing for a scene that is already forgotten.
    /// Returns what to tell of the scene's count if it was noted and a count is kept.
    /// A scene that went into the trash tells no words, a restored one its kept count.
    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<Option<CountToTell>, CatalogError>;

    /// Returns the counts of a project's scenes, leaving out the scenes in the trash.
    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<WordCount>, CatalogError>;
}
