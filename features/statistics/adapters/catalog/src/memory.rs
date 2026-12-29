use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use statistics_core::{
    CatalogError, CountToTell, ProjectLink, SceneLink, WordCount, WordCountCatalog,
};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;
use trash_support::{InMemoryKnownTrash, KnownTrash};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone)]
struct Kept {
    project: ProjectLink,
    words: u64,
    version: u64,
}

#[derive(Debug, Clone, Default)]
struct Counts {
    words: BTreeMap<SceneLink, Kept>,
}

const SCENE: &str = "scene";

#[derive(Debug)]
pub struct InMemoryWordCountCatalog {
    counts: Arc<RwLock<Counts>>,
    tombstones: InMemoryTombstones,
    trash: InMemoryKnownTrash,
}

impl InMemoryWordCountCatalog {
    /// Keeps the word counts in memory, and lays the tombstones of deleted scenes among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            counts: Arc::default(),
            trash: InMemoryKnownTrash::new(tombstones.clone()),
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
        let in_the_trash = !self
            .trash
            .in_the_trash_among(Some(&mut *transaction), SCENE, &[scene.as_str()])
            .await
            .map_err(CatalogError::backend)?
            .is_empty();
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
        if in_the_trash {
            return Ok(None);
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
        self.trash
            .forget(transaction, SCENE, scene.as_str())
            .await
            .map_err(CatalogError::backend)?;
        self.undo_on_rollback(transaction)?;
        self.write().words.remove(scene);

        Ok(())
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<Option<CountToTell>, CatalogError> {
        let noted = self
            .trash
            .note(transaction, SCENE, scene.as_str(), in_the_trash, version)
            .await
            .map_err(CatalogError::backend)?;
        if !noted {
            return Ok(None);
        }

        Ok(self.read().words.get(scene).map(|kept| CountToTell {
            project: kept.project.clone(),
            words: if in_the_trash { 0 } else { kept.words },
        }))
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<WordCount>, CatalogError> {
        let in_project: Vec<(SceneLink, u64)> = self
            .read()
            .words
            .iter()
            .filter(|(_, kept)| &kept.project == project)
            .map(|(scene, kept)| (scene.clone(), kept.words))
            .collect();
        let scenes: Vec<&str> = in_project.iter().map(|(scene, _)| scene.as_str()).collect();
        let in_the_trash: HashSet<String> = self
            .trash
            .in_the_trash_among(None, SCENE, &scenes)
            .await
            .map_err(CatalogError::backend)?;

        Ok(in_project
            .into_iter()
            .filter(|(scene, _)| !in_the_trash.contains(scene.as_str()))
            .map(|(scene, words)| WordCount { scene, words })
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
