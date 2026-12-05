use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use guests_core::{CatalogError, ProjectLink, ProjectNameCatalog};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

#[derive(Debug, Clone, Default)]
struct Names {
    /// Each project's name, and the version of the project it was told at.
    kept: HashMap<ProjectLink, (String, u64)>,
    /// The projects deleted, and when their tombstones were laid.
    tombstones: HashMap<ProjectLink, OffsetDateTime>,
}

/// The names projects go by, in memory.
#[derive(Debug, Default)]
pub struct InMemoryProjectNameCatalog {
    names: Arc<RwLock<Names>>,
}

impl InMemoryProjectNameCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Names> {
        self.names.read().expect("project names lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Names> {
        self.names.write().expect("project names lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let names = self.read().clone();
        let into = self.names.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("project names lock poisoned") = names;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl ProjectNameCatalog for InMemoryProjectNameCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut names = self.write();
        if names.tombstones.contains_key(project) {
            return Ok(());
        }
        if names
            .kept
            .get(project)
            .is_none_or(|(_, known)| *known < version)
        {
            names
                .kept
                .insert(project.clone(), (name.to_owned(), version));
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut names = self.write();
        names.kept.remove(project);
        names.tombstones.entry(project.clone()).or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut names = self.write();
        let mut old: Vec<(OffsetDateTime, ProjectLink)> = names
            .tombstones
            .iter()
            .filter(|(_, laid_at)| **laid_at < before)
            .map(|(project, laid_at)| (*laid_at, project.clone()))
            .collect();
        old.sort();
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, project) in &old {
            names.tombstones.remove(project);
        }

        Ok(old.len() as u64)
    }

    async fn name_of(&self, project: &ProjectLink) -> Result<Option<String>, CatalogError> {
        Ok(self.read().kept.get(project).map(|(name, _)| name.clone()))
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::project_names_suite::Workbench;

    struct InMemory(InMemoryProjectNameCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryProjectNameCatalog;

        async fn setup() -> Self {
            Self(
                InMemoryProjectNameCatalog::new(),
                InMemoryTransactions::new(),
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::project_names_suite::project_names_conformance_tests!(InMemory);
}
