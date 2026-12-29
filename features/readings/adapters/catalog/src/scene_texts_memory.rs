use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use readings_core::{Block, CatalogError, KnownSceneTexts, SceneLink};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone)]
struct Kept {
    blocks: Vec<Block>,
    version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Trashing {
    in_the_trash: bool,
    version: u64,
}

#[derive(Debug, Clone, Default)]
struct Texts {
    blocks: BTreeMap<SceneLink, Kept>,
    trashing: BTreeMap<SceneLink, Trashing>,
}

const SCENE: &str = "scene";

#[derive(Debug)]
pub struct InMemoryKnownSceneTexts {
    texts: Arc<RwLock<Texts>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownSceneTexts {
    /// Keeps the scenes' texts in memory, and lays the tombstones of deleted scenes among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            texts: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Texts> {
        self.texts.read().expect("scene text catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Texts> {
        self.texts
            .write()
            .expect("scene text catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let texts = self.read().clone();
        let into_texts = self.texts.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_texts
                .write()
                .expect("scene text catalog lock poisoned") = texts;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl KnownSceneTexts for InMemoryKnownSceneTexts {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        blocks: &[Block],
        version: u64,
    ) -> Result<bool, CatalogError> {
        if self
            .tombstones
            .is_laid(Some(&mut *transaction), SCENE, scene.as_str())
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(false);
        }
        self.undo_on_rollback(transaction)?;
        let mut texts = self.write();

        if texts
            .blocks
            .get(scene)
            .is_some_and(|held| held.version >= version)
        {
            return Ok(false);
        }
        texts.blocks.insert(
            scene.clone(),
            Kept {
                blocks: blocks.to_vec(),
                version,
            },
        );

        Ok(true)
    }

    async fn forget_scene(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, SCENE, scene.as_str(), at)
            .await
            .map_err(CatalogError::backend)?;
        self.undo_on_rollback(transaction)?;
        let mut texts = self.write();
        texts.blocks.remove(scene);
        texts.trashing.remove(scene);

        Ok(())
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<bool, CatalogError> {
        if self
            .tombstones
            .is_laid(Some(&mut *transaction), SCENE, scene.as_str())
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(false);
        }
        self.undo_on_rollback(transaction)?;
        let mut texts = self.write();

        if texts
            .trashing
            .get(scene)
            .is_some_and(|held| held.version >= version)
        {
            return Ok(false);
        }
        texts.trashing.insert(
            scene.clone(),
            Trashing {
                in_the_trash,
                version,
            },
        );

        Ok(true)
    }

    async fn texts_of(
        &self,
        scenes: &[SceneLink],
    ) -> Result<HashMap<SceneLink, Vec<Block>>, CatalogError> {
        let texts = self.read();

        Ok(scenes
            .iter()
            .filter_map(|scene| {
                texts
                    .blocks
                    .get(scene)
                    .map(|held| (scene.clone(), held.blocks.clone()))
            })
            .collect())
    }

    async fn in_the_trash_among(
        &self,
        scenes: &[SceneLink],
    ) -> Result<HashSet<SceneLink>, CatalogError> {
        let texts = self.read();

        Ok(scenes
            .iter()
            .filter(|scene| {
                texts
                    .trashing
                    .get(*scene)
                    .is_some_and(|held| held.in_the_trash)
            })
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(
        InMemoryKnownSceneTexts,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownSceneTexts;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownSceneTexts::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.1
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::scene_texts_suite::scene_texts_conformance_tests!(InMemory);
}
