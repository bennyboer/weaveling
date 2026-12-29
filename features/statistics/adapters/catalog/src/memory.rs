use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use statistics_core::{CatalogError, ProjectLink, SceneLink, WordCount, WordCountCatalog};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone)]
struct Kept {
    project: ProjectLink,
    words: u64,
    version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Trashing {
    in_the_trash: bool,
    version: u64,
}

#[derive(Debug, Clone, Default)]
struct Counts {
    words: BTreeMap<SceneLink, Kept>,
    trashing: BTreeMap<SceneLink, Trashing>,
}

const SCENE: &str = "scene";

#[derive(Debug)]
pub struct InMemoryWordCountCatalog {
    counts: Arc<RwLock<Counts>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryWordCountCatalog {
    /// Keeps the word counts in memory, and lays the tombstones of deleted scenes among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            counts: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Counts> {
        self.counts
            .read()
            .expect("word count catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Counts> {
        self.counts
            .write()
            .expect("word count catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let counts = self
            .counts
            .read()
            .expect("word count catalog lock poisoned")
            .clone();
        let into_counts = self.counts.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_counts
                .write()
                .expect("word count catalog lock poisoned") = counts;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl WordCountCatalog for InMemoryWordCountCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        project: &ProjectLink,
        words: u64,
        version: u64,
    ) -> Result<Option<u64>, CatalogError> {
        if self
            .tombstones
            .is_laid(Some(&mut *transaction), SCENE, scene.as_str())
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(None);
        }
        self.undo_on_rollback(transaction)?;
        let mut counts = self.write();

        let now = Kept {
            project: project.clone(),
            words,
            version,
        };
        let held = counts.words.entry(scene.clone()).or_insert(now.clone());

        if held.version <= version {
            *held = now;
        }

        Ok(Some(held.words))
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
        let mut counts = self.write();
        counts.words.remove(scene);
        counts.trashing.remove(scene);

        Ok(())
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), CatalogError> {
        if self
            .tombstones
            .is_laid(Some(&mut *transaction), SCENE, scene.as_str())
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let now = Trashing {
            in_the_trash,
            version,
        };
        let mut counts = self.write();
        let held = counts.trashing.entry(scene.clone()).or_insert(now);
        if held.version < version {
            *held = now;
        }

        Ok(())
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<WordCount>, CatalogError> {
        let counts = self.read();

        Ok(counts
            .words
            .iter()
            .filter(|(_, kept)| &kept.project == project)
            .filter(|(scene, _)| {
                !counts
                    .trashing
                    .get(*scene)
                    .is_some_and(|trashing| trashing.in_the_trash)
            })
            .map(|(scene, kept)| WordCount {
                scene: scene.clone(),
                words: kept.words,
            })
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
        InMemoryWordCountCatalog,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryWordCountCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryWordCountCatalog::new(tombstones.clone()),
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

    crate::suite::conformance_tests!(InMemory);
}
