use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use scenes_core::{
    CatalogError, ProjectLink, SceneCatalog, SceneEntry, SceneId, SceneSummary, SceneTitle,
};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone)]
struct Kept {
    project: ProjectLink,
    title: SceneTitle,
    title_version: u64,
    opening: String,
    opening_version: Option<u64>,
    in_the_trash: bool,
    trash_version: u64,
}

impl Kept {
    fn of(project: &ProjectLink) -> Self {
        Self {
            project: project.clone(),
            title: SceneTitle::untitled(),
            title_version: 0,
            opening: String::new(),
            opening_version: None,
            in_the_trash: false,
            trash_version: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Scenes {
    kept: BTreeMap<SceneId, Kept>,
}

#[derive(Debug)]
pub struct InMemorySceneCatalog {
    tombstones: InMemoryTombstones,
    scenes: Arc<RwLock<Scenes>>,
}

impl InMemorySceneCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            tombstones,
            scenes: Arc::default(),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Scenes> {
        self.scenes.read().expect("scene catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Scenes> {
        self.scenes.write().expect("scene catalog lock poisoned")
    }

    async fn change(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        changing: impl FnOnce(&mut Kept) + Send,
    ) -> Result<(), CatalogError> {
        if self
            .tombstones
            .is_laid(Some(transaction), crate::TOMBSTONE_KIND, &id.to_string())
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }

        changing(
            self.write()
                .kept
                .entry(id)
                .or_insert_with(|| Kept::of(project)),
        );

        Ok(())
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let scenes = self
            .scenes
            .read()
            .expect("scene catalog lock poisoned")
            .clone();
        let into_scenes = self.scenes.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_scenes.write().expect("scene catalog lock poisoned") = scenes;
        })
        .map_err(CatalogError::backend)
    }
}

fn to_summary(id: SceneId, kept: &Kept) -> SceneSummary {
    SceneSummary {
        id,
        project: kept.project.clone(),
        title: kept.title.clone(),
        opening: kept.opening.clone(),
    }
}

#[async_trait]
impl SceneCatalog for InMemorySceneCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.change(transaction, id, project, |_| {}).await
    }

    async fn retitle(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        title: &SceneTitle,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.change(transaction, id, project, |kept| {
            if kept.title_version < version {
                kept.title = title.clone();
                kept.title_version = version;
            }
        })
        .await
    }

    async fn note_opening(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        opening: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.change(transaction, id, project, |kept| {
            if kept.opening_version.is_none_or(|before| before <= version) {
                kept.opening = opening.to_owned();
                kept.opening_version = Some(version);
            }
        })
        .await
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.change(transaction, id, project, |kept| {
            if kept.trash_version < version {
                kept.in_the_trash = in_the_trash;
                kept.trash_version = version;
            }
        })
        .await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        _project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, &id.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;
        self.write().kept.remove(&id);

        Ok(())
    }

    async fn rewrite(
        &self,
        transaction: &mut Transaction,
        entry: &SceneEntry,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.change(transaction, entry.id, &entry.project, |kept| {
            kept.project = entry.project.clone();
            if kept.title_version <= entry.version {
                kept.title = entry.title.clone();
                kept.title_version = entry.version;
            }
            if kept
                .opening_version
                .is_none_or(|version| version <= entry.prose_version)
            {
                kept.opening = entry.opening.clone();
                kept.opening_version = Some(entry.prose_version);
            }
            if kept.trash_version <= entry.version {
                kept.in_the_trash = entry.in_the_trash;
                kept.trash_version = entry.version;
            }
        })
        .await
    }

    async fn forget_gone(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        at: OffsetDateTime,
    ) -> Result<Option<ProjectLink>, CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, &id.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;

        Ok(self.write().kept.remove(&id).map(|kept| kept.project))
    }

    async fn ids_after(
        &self,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, CatalogError> {
        let mut found: Vec<SceneId> = self
            .read()
            .kept
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(SceneId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.read().kept.len() as u64)
    }

    async fn summary_of(&self, id: SceneId) -> Result<Option<SceneSummary>, CatalogError> {
        Ok(self
            .read()
            .kept
            .get(&id)
            .filter(|kept| !kept.in_the_trash)
            .map(|kept| to_summary(id, kept)))
    }

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneSummary>, CatalogError> {
        Ok(self
            .read()
            .kept
            .iter()
            .filter(|(id, kept)| {
                &kept.project == project
                    && !kept.in_the_trash
                    && after.is_none_or(|last| **id > last)
            })
            .take(at_most)
            .map(|(id, kept)| to_summary(*id, kept))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::InMemoryQuotationRestylingTasks;
    use crate::suite::Workbench;

    struct InMemory(
        InMemorySceneCatalog,
        InMemoryQuotationRestylingTasks,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemorySceneCatalog;
        type Tasks = InMemoryQuotationRestylingTasks;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemorySceneCatalog::new(tombstones.clone()),
                InMemoryQuotationRestylingTasks::new(),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tasks(&self) -> &Self::Tasks {
            &self.1
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.2
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.3
        }

        async fn cleanup(self) {}
    }

    crate::suite::conformance_tests!(InMemory);
}
