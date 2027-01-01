use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use comments_core::{CatalogError, KnownOutlines, OutlinedSection, ProjectLink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use transactions::Transaction;

use crate::outlines_written::WrittenSection;

/// Each work's sections, at the version of the outline they were told at, in memory.
#[derive(Debug, Default)]
pub struct InMemoryKnownOutlines {
    outlines: Arc<RwLock<Outlines>>,
}

#[derive(Debug, Default, Clone)]
struct Outlines {
    kept: HashMap<ProjectLink, (Vec<OutlinedSection>, u64)>,
}

impl InMemoryKnownOutlines {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Outlines> {
        self.outlines.read().expect("outlines lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Outlines> {
        self.outlines.write().expect("outlines lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let outlines = self.read().clone();
        let into = self.outlines.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into.write().expect("outlines lock poisoned") = outlines;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl KnownOutlines for InMemoryKnownOutlines {
    async fn keep_outline(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        sections: &[OutlinedSection],
        version: u64,
    ) -> Result<(), CatalogError> {
        let newer = self
            .read()
            .kept
            .get(project)
            .is_none_or(|(_, kept)| *kept < version);
        if newer {
            self.undo_on_rollback(transaction)?;
            self.write()
                .kept
                .insert(project.clone(), (sections.to_vec(), version));
        }

        Ok(())
    }

    async fn outline_of(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<OutlinedSection>, CatalogError> {
        Ok(self
            .read()
            .kept
            .get(project)
            .map(|(sections, _)| sections.clone())
            .unwrap_or_default())
    }
}

#[derive(Serialize, Deserialize)]
struct Written {
    project: String,
    sections: Vec<WrittenSection>,
    version: u64,
}

/// Each work's sections, with the version of the outline they were told at.
impl Snapshotted for InMemoryKnownOutlines {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .kept
            .iter()
            .map(|(project, (sections, version))| Written {
                project: project.as_str().to_owned(),
                sections: crate::outlines_written::written(sections),
                version: *version,
            })
            .collect();
        written.sort_by(|one, other| one.project.cmp(&other.project));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        *self.write() = Outlines {
            kept: written
                .into_iter()
                .map(|each| {
                    (
                        ProjectLink::from(each.project),
                        (crate::outlines_written::read(each.sections), each.version),
                    )
                })
                .collect(),
        };

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tombstones::{InMemoryTombstones, Tombstones};
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::workbench::Workbench;

    struct InMemory(
        InMemoryKnownOutlines,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownOutlines;

        async fn setup() -> Self {
            Self(
                InMemoryKnownOutlines::new(),
                InMemoryTransactions::new(),
                InMemoryTombstones::new(),
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::outlines_suite::outlines_conformance_tests!(InMemory);

    #[tokio::test]
    async fn what_is_kept_comes_back_from_its_snapshot() {
        // given: a work's outline kept
        let bench = InMemory::setup().await;
        crate::outlines_suite::kept_at(&bench.committing(), "project_loom", 3).await;

        // when: it is written into a snapshot and put back into a store of its own
        let again = InMemoryKnownOutlines::new();
        again
            .put_back(bench.catalog().held())
            .expect("a snapshot should be read back");

        // then: the same outline is there
        assert_eq!(
            again
                .outline_of(&ProjectLink::from("project_loom"))
                .await
                .expect("asking should succeed"),
            crate::outlines_suite::the_loom()
        );
    }
}
