use std::collections::BTreeSet;
use std::sync::Arc;

use clock::Clock;
use eventsourcing::{AccountId, Version};
use limits::Limit;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::{
    Block, IdeaLink, ProjectLink, Scene, SceneId, SceneStore, SceneTitle, ScenesError, StoreError,
};

/// The scenes of one project.
/// The operator may set it otherwise, as `[limits] scenes_each_project`.
pub const SCENES_PER_PROJECT: Limit = Limit::of("scenes in one project", 10_000);

#[derive(Clone)]
pub struct SceneService {
    store: Arc<dyn SceneStore>,
    clock: Arc<dyn Clock>,
    each_project: Limit,
}

impl SceneService {
    pub fn new(store: Arc<dyn SceneStore>, clock: Arc<dyn Clock>) -> Self {
        Self {
            store,
            clock,
            each_project: SCENES_PER_PROJECT,
        }
    }

    pub fn keeping_scenes_each_project(self, most: usize) -> Self {
        Self {
            each_project: self.each_project.at_most(most),
            ..self
        }
    }

    pub async fn create(
        &self,
        transaction: &mut Transaction,
        project: &str,
    ) -> Result<Scene, ScenesError> {
        let scene = Scene::empty(
            SceneId::generate(self.clock.now()),
            ProjectLink::from(project),
        );
        let held = self
            .store
            .count_in_project(transaction, scene.project())
            .await?;
        self.each_project.assert_room_for(1, held)?;

        self.store.create(transaction, &scene).await?;

        Ok(scene)
    }

    pub async fn open(&self, id: &str) -> Result<Scene, ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self.store.load(id).await?)
    }

    pub async fn apply(
        &self,
        transaction: &mut Transaction,
        id: &str,
        update: &[u8],
    ) -> Result<(), ScenesError> {
        let id: SceneId = id.parse()?;
        if self
            .store
            .trashed_until(Some(&mut *transaction), id)
            .await?
            .is_some()
        {
            return Err(ScenesError::Store(StoreError::NotFound(id)));
        }

        Ok(self.store.apply(transaction, id, update).await?)
    }

    /// Writes an update into a scene that lies in the trash, as only a restyling does.
    /// A scene taken out of the trash meanwhile is refused as not in the trash.
    pub async fn apply_in_the_trash(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        update: &[u8],
    ) -> Result<(), ScenesError> {
        if self
            .store
            .trashed_until(Some(&mut *transaction), id)
            .await?
            .is_none()
        {
            return Err(ScenesError::NotTrashed);
        }

        Ok(self.store.apply(transaction, id, update).await?)
    }

    /// Puts a scene into the trash until the time given, and tells until when it stays there.
    /// A scene already in the trash stays until the time it was given first, whatever version is asked for.
    pub async fn trash(
        &self,
        transaction: &mut Transaction,
        id: &str,
        until: OffsetDateTime,
        expected: Option<Version>,
        deleted_by: Option<&AccountId>,
    ) -> Result<OffsetDateTime, ScenesError> {
        let id: SceneId = id.parse()?;
        if let Some(kept) = self
            .store
            .trashed_until(Some(&mut *transaction), id)
            .await?
        {
            return Ok(kept);
        }
        self.assert_held_at(transaction, id, expected).await?;

        Ok(self.store.trash(transaction, id, until, deleted_by).await?)
    }

    /// Takes a scene out of the trash, refusing one that is not there.
    pub async fn restore(
        &self,
        transaction: &mut Transaction,
        id: &str,
    ) -> Result<(), ScenesError> {
        let id: SceneId = id.parse()?;
        if !self.store.restore(transaction, id).await? {
            return Err(ScenesError::NotTrashed);
        }

        Ok(())
    }

    pub async fn trashed_until(
        &self,
        within: Option<&mut Transaction>,
        id: &str,
    ) -> Result<Option<OffsetDateTime>, ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self.store.trashed_until(within, id).await?)
    }

    /// Refuses a scene that does not lie in the trash.
    pub async fn assert_in_the_trash(
        &self,
        transaction: &mut Transaction,
        id: &str,
    ) -> Result<(), ScenesError> {
        if self.trashed_until(Some(transaction), id).await?.is_none() {
            return Err(ScenesError::NotTrashed);
        }

        Ok(())
    }

    /// Refuses a change to a scene in the trash.
    async fn assert_not_trashed(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
    ) -> Result<(), ScenesError> {
        if self
            .store
            .trashed_until(Some(transaction), id)
            .await?
            .is_some()
        {
            return Err(ScenesError::Trashed);
        }

        Ok(())
    }

    pub async fn untold(&self, at_most: usize) -> Result<Vec<SceneId>, ScenesError> {
        Ok(self.store.untold(at_most).await?)
    }

    pub async fn in_project(
        &self,
        project: &str,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, ScenesError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self
            .store
            .in_project(&ProjectLink::from(project), after, at_most)
            .await?)
    }

    pub async fn retitle(
        &self,
        transaction: &mut Transaction,
        id: &str,
        title: &str,
        expected: Option<Version>,
    ) -> Result<Version, ScenesError> {
        let id: SceneId = id.parse()?;
        let title = SceneTitle::new(title)?;
        self.assert_not_trashed(transaction, id).await?;
        self.assert_held_at(transaction, id, expected).await?;
        self.store.retitle(transaction, id, &title).await?;

        self.reached(transaction, id).await
    }

    pub async fn announce_word_count(
        &self,
        transaction: &mut Transaction,
        id: &str,
        words: usize,
        as_of: u64,
    ) -> Result<(), ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self
            .store
            .announce_word_count(transaction, id, words, as_of)
            .await?)
    }

    pub async fn ids_after(
        &self,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, ScenesError> {
        Ok(self.store.ids_after(after, at_most).await?)
    }

    pub async fn version_of(&self, id: &str) -> Result<u64, ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self.store.version_of(id).await?)
    }

    pub async fn prose_version_of(&self, id: &str) -> Result<u64, ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self.store.prose_version_of(id).await?)
    }

    pub async fn announce_opening(
        &self,
        transaction: &mut Transaction,
        id: &str,
        opening: &str,
        as_of: u64,
    ) -> Result<(), ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self
            .store
            .announce_opening(transaction, id, opening, as_of)
            .await?)
    }

    pub async fn announce_assets(
        &self,
        transaction: &mut Transaction,
        id: &str,
        assets: &BTreeSet<String>,
        as_of: u64,
    ) -> Result<(), ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self
            .store
            .announce_assets(transaction, id, assets, as_of)
            .await?)
    }

    pub async fn announce_text(
        &self,
        transaction: &mut Transaction,
        id: &str,
        blocks: &[Block],
        as_of: u64,
    ) -> Result<(), ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self
            .store
            .announce_text(transaction, id, blocks, as_of)
            .await?)
    }

    pub async fn link(
        &self,
        transaction: &mut Transaction,
        id: &str,
        idea: &str,
        expected: Option<Version>,
    ) -> Result<Version, ScenesError> {
        let id: SceneId = id.parse()?;
        self.assert_not_trashed(transaction, id).await?;
        self.assert_held_at(transaction, id, expected).await?;
        self.store
            .link(transaction, id, &IdeaLink::from(idea))
            .await?;

        self.reached(transaction, id).await
    }

    pub async fn unlink(
        &self,
        transaction: &mut Transaction,
        id: &str,
        idea: &str,
        expected: Option<Version>,
    ) -> Result<Version, ScenesError> {
        let id: SceneId = id.parse()?;
        self.assert_not_trashed(transaction, id).await?;
        self.assert_held_at(transaction, id, expected).await?;
        self.store
            .unlink(transaction, id, &IdeaLink::from(idea))
            .await?;

        self.reached(transaction, id).await
    }

    pub async fn unlink_everywhere(
        &self,
        transaction: &mut Transaction,
        idea: &str,
    ) -> Result<(), ScenesError> {
        Ok(self
            .store
            .unlink_everywhere(transaction, &IdeaLink::from(idea))
            .await?)
    }

    pub async fn delete(&self, transaction: &mut Transaction, id: &str) -> Result<(), ScenesError> {
        let id: SceneId = id.parse()?;

        Ok(self.store.delete(transaction, id).await?)
    }

    /// Refuses a change expected at another version than the scene is at.
    async fn assert_held_at(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        expected: Option<Version>,
    ) -> Result<(), ScenesError> {
        let Some(expected) = expected else {
            return Ok(());
        };

        if self.reached(transaction, id).await? == expected {
            Ok(())
        } else {
            Err(ScenesError::Outdated {
                scene: id,
                expected,
            })
        }
    }

    async fn reached(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
    ) -> Result<Version, ScenesError> {
        Ok(Version::of(
            self.store.version_within(transaction, id).await?,
        ))
    }
}
