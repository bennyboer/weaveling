use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use blocks_core::{
    BlockCatalog, BlockId, BlockSummary, BlockedBy, CatalogError, KnownProjects, ProjectLink,
};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

/// The active blocks, in the order they were made, kept in memory.
#[derive(Debug, Default)]
pub struct InMemoryBlockCatalog {
    active: Arc<RwLock<Vec<BlockSummary>>>,
}

/// A project as known here: its name as of when it was given, or that it is deleted.
#[derive(Debug, Clone)]
enum Known {
    Named { name: String, at: OffsetDateTime },
    Deleted,
}

/// The projects known to blocks, kept in memory.
#[derive(Debug, Default)]
pub struct InMemoryKnownProjects {
    known: Arc<RwLock<HashMap<ProjectLink, Known>>>,
}

impl InMemoryBlockCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let before = self
            .active
            .read()
            .expect("block catalog lock poisoned")
            .clone();
        let into = self.active.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("block catalog lock poisoned") = before;
        })
        .map_err(unreachable)
    }
}

impl InMemoryKnownProjects {
    pub fn new() -> Self {
        Self::default()
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let before = self
            .known
            .read()
            .expect("known projects lock poisoned")
            .clone();
        let into = self.known.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known projects lock poisoned") = before;
        })
        .map_err(unreachable)
    }
}

fn unreachable(failure: Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

#[async_trait]
impl BlockCatalog for InMemoryBlockCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &BlockSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut active = self.active.write().expect("block catalog lock poisoned");
        if !active.iter().any(|held| held.id == summary.id) {
            active.push(summary.clone());
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.active
            .write()
            .expect("block catalog lock poisoned")
            .retain(|held| &held.id != block);

        Ok(())
    }

    async fn of(&self, by: &BlockedBy) -> Result<Vec<BlockSummary>, CatalogError> {
        Ok(self
            .active
            .read()
            .expect("block catalog lock poisoned")
            .iter()
            .filter(|held| &held.by == by)
            .cloned()
            .collect())
    }
}

#[async_trait]
impl KnownProjects for InMemoryKnownProjects {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        name: &str,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut known = self.known.write().expect("known projects lock poisoned");
        let newer = match known.get(project) {
            None => true,
            Some(Known::Named { at: kept, .. }) => at >= *kept,
            Some(Known::Deleted) => false,
        };
        if newer {
            known.insert(
                project.clone(),
                Known::Named {
                    name: name.to_owned(),
                    at,
                },
            );
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        _at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.known
            .write()
            .expect("known projects lock poisoned")
            .insert(project.clone(), Known::Deleted);

        Ok(())
    }

    async fn names_of(
        &self,
        projects: &[ProjectLink],
    ) -> Result<HashMap<ProjectLink, String>, CatalogError> {
        let known = self.known.read().expect("known projects lock poisoned");

        Ok(projects
            .iter()
            .filter_map(|project| match known.get(project) {
                Some(Known::Named { name, .. }) => Some((project.clone(), name.clone())),
                Some(Known::Deleted) | None => None,
            })
            .collect())
    }

    async fn named(&self, project: &ProjectLink) -> Result<Option<String>, CatalogError> {
        Ok(
            match self
                .known
                .read()
                .expect("known projects lock poisoned")
                .get(project)
            {
                Some(Known::Named { name, .. }) => Some(name.clone()),
                Some(Known::Deleted) | None => None,
            },
        )
    }
}
