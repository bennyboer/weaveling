use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

use crate::{KnownProjects, ProjectNames, ProjectTrash, ProjectsError};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Default)]
struct Row {
    name: Option<(String, Version)>,
    trash: Option<(bool, Version)>,
}

type Rows = HashMap<String, Row>;

/// What a feature keeps of the projects, in memory.
/// What a transaction wrote is undone when it rolls back.
#[derive(Debug)]
pub struct InMemoryKnownProjects {
    rows: Arc<RwLock<Rows>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownProjects {
    /// Keeps the projects in memory, and lays their tombstones among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            rows: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Rows> {
        self.rows.read().expect("known projects lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Rows> {
        self.rows.write().expect("known projects lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), ProjectsError> {
        let rows = self.read().clone();
        let into_rows = self.rows.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_rows.write().expect("known projects lock poisoned") = rows;
        })
        .map_err(ProjectsError::backend)
    }

    async fn is_forgotten(&self, project: &str) -> Result<bool, ProjectsError> {
        self.tombstones
            .is_laid(None, crate::TOMBSTONE_KIND, project)
            .await
            .map_err(ProjectsError::backend)
    }
}

#[async_trait]
impl KnownProjects for InMemoryKnownProjects {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), ProjectsError> {
        self.undo_on_rollback(transaction)?;
        if self.is_forgotten(project).await? {
            return Ok(());
        }

        let mut rows = self.write();
        let row = rows.entry(project.to_owned()).or_default();
        if row.name.as_ref().is_none_or(|(_, kept)| *kept < version) {
            row.name = Some((name.to_owned(), version));
        }

        Ok(())
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        in_the_trash: bool,
        version: Version,
    ) -> Result<(), ProjectsError> {
        self.undo_on_rollback(transaction)?;
        if self.is_forgotten(project).await? {
            return Ok(());
        }

        let mut rows = self.write();
        let row = rows.entry(project.to_owned()).or_default();
        if row.trash.is_none_or(|(_, kept)| kept < version) {
            row.trash = Some((in_the_trash, version));
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), ProjectsError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, project, at)
            .await
            .map_err(ProjectsError::backend)?;
        self.write().remove(project);

        Ok(())
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        self.tombstones
            .laid_among(within, crate::TOMBSTONE_KIND, projects)
            .await
            .map_err(ProjectsError::backend)
    }
}

#[async_trait]
impl ProjectNames for InMemoryKnownProjects {
    async fn names_of(
        &self,
        _within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashMap<String, String>, ProjectsError> {
        let rows = self.read();

        Ok(projects
            .iter()
            .filter_map(|project| {
                let (name, _) = rows.get(*project)?.name.clone()?;

                Some(((*project).to_owned(), name))
            })
            .collect())
    }
}

#[async_trait]
impl ProjectTrash for InMemoryKnownProjects {
    async fn in_the_trash_among(
        &self,
        _within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        let rows = self.read();

        Ok(projects
            .iter()
            .filter(|project| {
                rows.get(**project)
                    .and_then(|row| row.trash)
                    .is_some_and(|(in_the_trash, _)| in_the_trash)
            })
            .map(|project| (*project).to_owned())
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
        InMemoryKnownProjects,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryKnownProjects;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownProjects::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn store(&self) -> &Self::Store {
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

    crate::conformance_tests!(InMemory);
}
