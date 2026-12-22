use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::{KnownProjects, ProjectNames, ProjectTrash, ProjectsError};

#[derive(Debug, Clone, Default)]
struct Row {
    name: Option<(String, Version)>,
    trash: Option<(bool, Version)>,
}

#[derive(Debug, Clone, Default)]
struct Kept {
    rows: HashMap<String, Row>,
    tombstones: HashMap<String, OffsetDateTime>,
}

impl Kept {
    /// The row of a project still known, begun if there is none; none for a forgotten project.
    fn row_of(&mut self, project: &str) -> Option<&mut Row> {
        if self.tombstones.contains_key(project) {
            return None;
        }

        Some(self.rows.entry(project.to_owned()).or_default())
    }
}

/// What a feature keeps of the projects, in memory.
/// What a transaction wrote is undone when it rolls back.
#[derive(Debug, Default)]
pub struct InMemoryKnownProjects {
    kept: Arc<RwLock<Kept>>,
}

impl InMemoryKnownProjects {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Kept> {
        self.kept.read().expect("known projects lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Kept> {
        self.kept.write().expect("known projects lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), ProjectsError> {
        let kept = self.read().clone();
        let into_kept = self.kept.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into_kept.write().expect("known projects lock poisoned") = kept;
        })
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

        if let Some(row) = self.write().row_of(project)
            && row.name.as_ref().is_none_or(|(_, kept)| *kept < version)
        {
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

        if let Some(row) = self.write().row_of(project)
            && row.trash.is_none_or(|(_, kept)| kept < version)
        {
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
        let mut kept = self.write();

        kept.rows.remove(project);
        kept.tombstones.entry(project.to_owned()).or_insert(at);

        Ok(())
    }

    async fn deleted_among(
        &self,
        _within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        let kept = self.read();

        Ok(projects
            .iter()
            .filter(|project| kept.tombstones.contains_key(**project))
            .map(|project| (*project).to_owned())
            .collect())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ProjectsError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();

        let oldest: BTreeMap<(OffsetDateTime, String), String> = kept
            .tombstones
            .iter()
            .filter(|(_, laid)| **laid < before)
            .map(|(project, laid)| ((*laid, project.clone()), project.clone()))
            .collect();
        let forgotten: Vec<String> = oldest
            .into_values()
            .take(usize::try_from(at_most).unwrap_or(usize::MAX))
            .collect();
        for project in &forgotten {
            kept.tombstones.remove(project);
        }

        Ok(forgotten.len() as u64)
    }
}

#[async_trait]
impl ProjectNames for InMemoryKnownProjects {
    async fn names_of(
        &self,
        _within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashMap<String, String>, ProjectsError> {
        let kept = self.read();

        Ok(projects
            .iter()
            .filter_map(|project| {
                let (name, _) = kept.rows.get(*project)?.name.clone()?;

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
        let kept = self.read();

        Ok(projects
            .iter()
            .filter(|project| {
                kept.rows
                    .get(**project)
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
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryKnownProjects, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryKnownProjects;

        async fn setup() -> Self {
            Self(InMemoryKnownProjects::new(), InMemoryTransactions::new())
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
