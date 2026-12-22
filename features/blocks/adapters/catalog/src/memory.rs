use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use blocks_core::{
    AddressDigest, BlockCatalog, BlockId, BlockSummary, BlockedBy, BlockedSubject, CatalogError,
    KnownAccounts, KnownProjects, ProjectLink,
};
use eventsourcing::{AccountId, Version};
use time::OffsetDateTime;
use transacting::Transaction;

/// The active blocks, and since when each lifted one is lifted, kept in memory.
#[derive(Debug, Default)]
pub struct InMemoryBlockCatalog {
    active: Arc<RwLock<Vec<BlockSummary>>>,
    lifted: Arc<RwLock<HashMap<BlockId, OffsetDateTime>>>,
}

/// A project as known here: its name as of the version that gave it, or since when it is deleted.
#[derive(Debug, Clone)]
enum KnownProject {
    Named { name: String, version: Version },
    Deleted { laid_at: OffsetDateTime },
}

/// The projects known to blocks, kept in memory.
#[derive(Debug, Default)]
pub struct InMemoryKnownProjects {
    known: Arc<RwLock<HashMap<ProjectLink, KnownProject>>>,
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
        let lifted_before = self
            .lifted
            .read()
            .expect("block catalog lock poisoned")
            .clone();
        let into_lifted = self.lifted.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("block catalog lock poisoned") = before;
            *into_lifted.write().expect("block catalog lock poisoned") = lifted_before;
        })
        .map_err(CatalogError::backend)
    }
}

impl InMemoryBlockCatalog {
    /// At most `at_most` of the active blocks that are wanted, by their ids, after the one given.
    fn page(
        &self,
        wanted: impl Fn(&BlockSummary) -> bool,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Vec<BlockSummary> {
        let mut found: Vec<BlockSummary> = self
            .active
            .read()
            .expect("block catalog lock poisoned")
            .iter()
            .filter(|held| wanted(held) && after.is_none_or(|after| &held.id > after))
            .cloned()
            .collect();
        found.sort_by_key(|held| held.id);
        found.truncate(at_most);

        found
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
        .map_err(CatalogError::backend)
    }
}

/// Each account's address, by its digest, kept in memory.
#[derive(Debug, Default)]
pub struct InMemoryKnownAccounts {
    known: Arc<RwLock<HashMap<AccountId, AddressDigest>>>,
    tombstones: Arc<RwLock<HashMap<AccountId, OffsetDateTime>>>,
}

impl InMemoryKnownAccounts {
    pub fn new() -> Self {
        Self::default()
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let before = self
            .known
            .read()
            .expect("known accounts lock poisoned")
            .clone();
        let into = self.known.clone();
        let tombstones_before = self
            .tombstones
            .read()
            .expect("known accounts lock poisoned")
            .clone();
        let into_tombstones = self.tombstones.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("known accounts lock poisoned") = before;
            *into_tombstones
                .write()
                .expect("known accounts lock poisoned") = tombstones_before;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl KnownAccounts for InMemoryKnownAccounts {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        address: &AddressDigest,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if self
            .tombstones
            .read()
            .expect("known accounts lock poisoned")
            .contains_key(account)
        {
            return Ok(());
        }
        self.known
            .write()
            .expect("known accounts lock poisoned")
            .entry(account.clone())
            .or_insert_with(|| address.clone());

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<Option<AddressDigest>, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let forgotten = self
            .known
            .write()
            .expect("known accounts lock poisoned")
            .remove(account);
        self.tombstones
            .write()
            .expect("known accounts lock poisoned")
            .entry(account.clone())
            .or_insert(at);

        Ok(forgotten)
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut tombstones = self
            .tombstones
            .write()
            .expect("known accounts lock poisoned");
        let mut due: Vec<(OffsetDateTime, AccountId)> = tombstones
            .iter()
            .filter(|(_, laid)| **laid < before)
            .map(|(account, laid)| (*laid, account.clone()))
            .collect();
        due.sort_by(|(one, first), (other, second)| {
            one.cmp(other)
                .then_with(|| first.as_str().cmp(second.as_str()))
        });
        due.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, account) in &due {
            tombstones.remove(account);
        }

        Ok(due.len() as u64)
    }

    async fn account_at(
        &self,
        _within: Option<&mut Transaction>,
        address: &AddressDigest,
    ) -> Result<Option<AccountId>, CatalogError> {
        let known = self.known.read().expect("known accounts lock poisoned");
        let mut there = known
            .iter()
            .filter(|(_, held)| *held == address)
            .map(|(account, _)| account);

        Ok(match (there.next(), there.next()) {
            (Some(account), None) => Some(account.clone()),
            _ => None,
        })
    }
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

    async fn of_after(
        &self,
        by: &BlockedBy,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        Ok(self.page(|held| &held.by == by, after, at_most))
    }

    async fn against_after(
        &self,
        subject: &BlockedSubject,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        Ok(self.page(|held| &held.subject == subject, after, at_most))
    }

    async fn of(
        &self,
        _within: Option<&mut Transaction>,
        by: &BlockedBy,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        Ok(self.page(|held| &held.by == by, None, usize::MAX))
    }

    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.lifted
            .write()
            .expect("block catalog lock poisoned")
            .insert(*block, at);

        Ok(())
    }

    async fn forget_lifted(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.lifted
            .write()
            .expect("block catalog lock poisoned")
            .remove(block);

        Ok(())
    }

    async fn lifted_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<BlockId>, CatalogError> {
        let mut due: Vec<(OffsetDateTime, BlockId)> = self
            .lifted
            .read()
            .expect("block catalog lock poisoned")
            .iter()
            .filter(|(_, at)| **at < before)
            .map(|(block, at)| (*at, *block))
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due.into_iter().map(|(_, block)| block).collect())
    }
}

#[async_trait]
impl KnownProjects for InMemoryKnownProjects {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        name: &str,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut known = self.known.write().expect("known projects lock poisoned");
        let newer = match known.get(project) {
            None => true,
            Some(KnownProject::Named { version: kept, .. }) => version > *kept,
            Some(KnownProject::Deleted { .. }) => false,
        };
        if newer {
            known.insert(
                project.clone(),
                KnownProject::Named {
                    name: name.to_owned(),
                    version,
                },
            );
        }

        Ok(())
    }

    async fn lay_tombstone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut known = self.known.write().expect("known projects lock poisoned");
        if !matches!(known.get(project), Some(KnownProject::Deleted { .. })) {
            known.insert(project.clone(), KnownProject::Deleted { laid_at: at });
        }

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut known = self.known.write().expect("known projects lock poisoned");
        let mut old: Vec<(ProjectLink, OffsetDateTime)> = known
            .iter()
            .filter_map(|(project, kept)| {
                let KnownProject::Deleted { laid_at } = kept else {
                    return None;
                };

                (*laid_at < before).then(|| (project.clone(), *laid_at))
            })
            .collect();
        old.sort_by_key(|(_, laid_at)| *laid_at);
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (project, _) in &old {
            known.remove(project);
        }

        Ok(old.len() as u64)
    }

    async fn names_of(
        &self,
        projects: &[ProjectLink],
    ) -> Result<HashMap<ProjectLink, String>, CatalogError> {
        let known = self.known.read().expect("known projects lock poisoned");

        Ok(projects
            .iter()
            .filter_map(|project| match known.get(project) {
                Some(KnownProject::Named { name, .. }) => Some((project.clone(), name.clone())),
                Some(KnownProject::Deleted { .. }) | None => None,
            })
            .collect())
    }

    async fn named(
        &self,
        _within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<Option<String>, CatalogError> {
        Ok(
            match self
                .known
                .read()
                .expect("known projects lock poisoned")
                .get(project)
            {
                Some(KnownProject::Named { name, .. }) => Some(name.clone()),
                Some(KnownProject::Deleted { .. }) | None => None,
            },
        )
    }

    async fn has_tombstone(
        &self,
        _within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError> {
        Ok(matches!(
            self.known
                .read()
                .expect("known projects lock poisoned")
                .get(project),
            Some(KnownProject::Deleted { .. })
        ))
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory {
        catalog: InMemoryBlockCatalog,
        projects: InMemoryKnownProjects,
        accounts: InMemoryKnownAccounts,
        transactions: InMemoryTransactions,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryBlockCatalog;
        type Accounts = InMemoryKnownAccounts;
        type Projects = InMemoryKnownProjects;

        async fn setup() -> Self {
            Self {
                catalog: InMemoryBlockCatalog::new(),
                accounts: InMemoryKnownAccounts::new(),
                projects: InMemoryKnownProjects::new(),
                transactions: InMemoryTransactions::new(),
            }
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn projects(&self) -> &Self::Projects {
            &self.projects
        }

        fn accounts(&self) -> &Self::Accounts {
            &self.accounts
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
