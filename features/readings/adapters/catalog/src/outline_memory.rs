use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::Version;
use outline_support::{InMemoryKnownOutlines, KnownOutlines};
use readings_core::{CatalogError, KnownWorks, OutlinedSection, ProjectLink, WorkOutline};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Default)]
struct Work {
    title: Option<(String, u64)>,
    language: Option<(Option<String>, u64)>,
}

type Works = BTreeMap<ProjectLink, Work>;

const WORK: &str = "work";

/// The works' titles and languages in memory, and their outlines kept with `outline-support` beside them.
#[derive(Debug)]
pub struct InMemoryKnownWorks {
    works: Arc<RwLock<Works>>,
    outlines: InMemoryKnownOutlines,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownWorks {
    /// Keeps the works in memory, and lays the tombstones of deleted works and outlines among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            works: Arc::default(),
            outlines: InMemoryKnownOutlines::new(tombstones.clone()),
            tombstones,
        }
    }

    async fn is_gone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError> {
        self.tombstones
            .is_laid(Some(transaction), WORK, project.as_str())
            .await
            .map_err(CatalogError::backend)
    }

    fn read(&self) -> RwLockReadGuard<'_, Works> {
        self.works.read().expect("outline catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Works> {
        self.works.write().expect("outline catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let works = self.read().clone();
        let into_works = self.works.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_works.write().expect("outline catalog lock poisoned") = works;
        })
        .map_err(CatalogError::backend)
    }
}

fn is_newer<T>(kept: &Option<(T, u64)>, version: u64) -> bool {
    kept.as_ref().is_none_or(|(_, held)| *held < version)
}

#[async_trait]
impl KnownWorks for InMemoryKnownWorks {
    async fn keep_outline(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        sections: &[OutlinedSection],
        version: u64,
    ) -> Result<bool, CatalogError> {
        self.outlines
            .remember(
                transaction,
                project.as_str(),
                &crate::kept::works::to_outlined(sections),
                Version::of(version),
            )
            .await
            .map_err(CatalogError::backend)
    }

    async fn keep_title(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        title: &str,
        version: u64,
    ) -> Result<bool, CatalogError> {
        if self.is_gone(transaction, project).await? {
            return Ok(false);
        }
        self.undo_on_rollback(transaction)?;
        let mut works = self.write();
        let work = works.entry(project.clone()).or_default();
        if !is_newer(&work.title, version) {
            return Ok(false);
        }
        work.title = Some((title.to_owned(), version));

        Ok(true)
    }

    async fn keep_language(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        language: Option<&str>,
        version: u64,
    ) -> Result<bool, CatalogError> {
        if self.is_gone(transaction, project).await? {
            return Ok(false);
        }
        self.undo_on_rollback(transaction)?;
        let mut works = self.write();
        let work = works.entry(project.clone()).or_default();
        if !is_newer(&work.language, version) {
            return Ok(false);
        }
        work.language = Some((language.map(str::to_owned), version));

        Ok(true)
    }

    async fn forget_work(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, WORK, project.as_str(), at)
            .await
            .map_err(CatalogError::backend)?;
        self.outlines
            .forget(transaction, project.as_str(), at)
            .await
            .map_err(CatalogError::backend)?;
        self.undo_on_rollback(transaction)?;
        self.write().remove(project);

        Ok(())
    }

    async fn outline_of(&self, project: &ProjectLink) -> Result<Option<WorkOutline>, CatalogError> {
        let sections = self
            .outlines
            .sections_of(None, project.as_str())
            .await
            .map_err(CatalogError::backend)?;
        let work = self.read().get(project).cloned();
        if work.is_none() && sections.is_none() {
            return Ok(None);
        }
        let work = work.unwrap_or_default();

        Ok(Some(WorkOutline {
            title: work.title.map(|(title, _)| title).unwrap_or_default(),
            language: work.language.and_then(|(language, _)| language),
            sections: sections
                .map(crate::kept::works::from_outlined)
                .unwrap_or_default(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryKnownWorks, InMemoryTombstones, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownWorks;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownWorks::new(tombstones.clone()),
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

    crate::outline_suite::outline_conformance_tests!(InMemory);
}
