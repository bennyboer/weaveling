use std::collections::BTreeSet;

use async_trait::async_trait;
use eventsourcing::AccountId;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::{Failure, LostRace, Transaction};

use crate::{Block, IdeaLink, ProjectLink, Scene, SceneId, SceneTitle};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("scene {0} was not found")]
    NotFound(SceneId),
    #[error("scene {0} already exists")]
    Conflict(SceneId),
    #[error("the update offered to scene {0} could not be applied")]
    Unusable(SceneId),
    #[error("the scene store failed: {0}")]
    Backend(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl StoreError {
    /// The store's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

impl LostRace for StoreError {
    fn lost_race(&self) -> bool {
        false
    }
}

impl From<Failure> for StoreError {
    fn from(failure: Failure) -> Self {
        StoreError::backend(failure)
    }
}

/// Personal data: what the author wrote in each scene.
/// `scenes` keeps each scene's title and project.
/// `scene_updates` keeps the scene's text as Yjs updates and snapshots.
/// Older updates are folded into a snapshot and dropped.
/// `scene_ideas` keeps which ideas each scene links.
/// Its settled text also goes out whole, as a state message, and the outbox keeps the newest one published.
/// Kept so that authors can write their scenes.
/// `scenes` also keeps until when a scene in the trash stays there.
/// Cleaned up: deleting a scene removes all three, and the outbox forgets what the scene published.
/// A scene is deleted by `purge-the-scenes-trash` once its time in the trash is over, by hand from the trash,
/// or by `delete-scenes-of-deleted-project`.
/// `unlink-deleted-idea` drops the links to a deleted idea.
#[async_trait]
pub trait SceneStore: Send + Sync {
    async fn create(&self, transaction: &mut Transaction, scene: &Scene) -> Result<(), StoreError>;

    async fn load(&self, id: SceneId) -> Result<Scene, StoreError>;

    async fn apply(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        update: &[u8],
    ) -> Result<(), StoreError>;

    async fn retitle(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        title: &SceneTitle,
    ) -> Result<(), StoreError>;

    async fn announce_word_count(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        words: usize,
        as_of: u64,
    ) -> Result<(), StoreError>;

    /// Tells the scene's opening, as read at the given prose version.
    async fn announce_opening(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        opening: &str,
        as_of: u64,
    ) -> Result<(), StoreError>;

    /// Tells which assets the scene holds, as counted at the given prose version.
    async fn announce_assets(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        assets: &BTreeSet<String>,
        as_of: u64,
    ) -> Result<(), StoreError>;

    /// Tells the scene's text as a reader sees it, as read at the given prose version.
    async fn announce_text(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        blocks: &[Block],
        as_of: u64,
    ) -> Result<(), StoreError>;

    async fn link(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        idea: &IdeaLink,
    ) -> Result<(), StoreError>;

    async fn unlink(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        idea: &IdeaLink,
    ) -> Result<(), StoreError>;

    async fn unlink_everywhere(
        &self,
        transaction: &mut Transaction,
        idea: &IdeaLink,
    ) -> Result<(), StoreError>;

    async fn delete(&self, transaction: &mut Transaction, id: SceneId) -> Result<(), StoreError>;

    /// Puts a scene into the trash until the time given, moves its version on and tells it with its title.
    /// A scene already in the trash stays until the time it was given first, and nothing is told.
    /// Tells until when the scene stays in the trash. Who deleted it is only told, not kept.
    async fn trash(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        until: OffsetDateTime,
        deleted_by: Option<&AccountId>,
    ) -> Result<OffsetDateTime, StoreError>;

    /// Takes a scene out of the trash, moves its version on and tells it.
    /// Tells whether the scene was in the trash; one that was not is left as it is.
    async fn restore(&self, transaction: &mut Transaction, id: SceneId)
    -> Result<bool, StoreError>;

    /// Until when a scene in the trash stays there, or nothing for a scene not in the trash.
    async fn trashed_until(
        &self,
        within: Option<&mut Transaction>,
        id: SceneId,
    ) -> Result<Option<OffsetDateTime>, StoreError>;

    async fn in_project(
        &self,
        project: &ProjectLink,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, StoreError>;

    /// How many scenes the project holds, as the transaction sees them.
    async fn count_in_project(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<usize, StoreError>;

    async fn version_of(&self, id: SceneId) -> Result<u64, StoreError>;

    async fn prose_version_of(&self, id: SceneId) -> Result<u64, StoreError>;

    async fn version_within(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
    ) -> Result<u64, StoreError>;

    async fn untold(&self, at_most: usize) -> Result<Vec<SceneId>, StoreError>;

    /// The ids of every scene held, those in the trash too, that come after `after`,
    /// at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, StoreError>;
}
