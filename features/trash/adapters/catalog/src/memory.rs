use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::AccountId;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;
use trash_core::{After, CatalogError, Kind, Listed, ProjectLink, TrashList, Within};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// What is kept of a thing in the trash beyond its project and version, which a restored thing no longer keeps.
#[derive(Debug, Clone)]
struct InTheTrash {
    title: String,
    deleted_by: Option<AccountId>,
    trashed_at: OffsetDateTime,
    until: OffsetDateTime,
    private: bool,
    taken_along: u32,
    within: Option<Within>,
}

#[derive(Debug, Clone)]
struct Kept {
    project: ProjectLink,
    version: u64,
    in_the_trash: Option<InTheTrash>,
}

type Things = BTreeMap<(Kind, String), Kept>;

#[derive(Debug)]
pub struct InMemoryTrashList {
    things: Arc<RwLock<Things>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryTrashList {
    /// Keeps the list in memory, and lays the tombstones of things deleted for good among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            things: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Things> {
        self.things.read().expect("trash list lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Things> {
        self.things.write().expect("trash list lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let things = self.read().clone();
        let into_things = self.things.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_things.write().expect("trash list lock poisoned") = things;
        })
        .map_err(CatalogError::backend)
    }

    /// Keeps what is now known of a thing, unless it is gone for good or a newer version is kept.
    async fn note(
        &self,
        transaction: &mut Transaction,
        kind: Kind,
        id: &str,
        now: Kept,
    ) -> Result<(), CatalogError> {
        if self
            .tombstones
            .is_laid(Some(&mut *transaction), kind.as_str(), id)
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        self.undo_on_rollback(transaction)?;
        let mut things = self.write();
        let held = things.entry((kind, id.to_owned())).or_insert(now.clone());
        if held.version < now.version {
            *held = now;
        }

        Ok(())
    }
}

#[async_trait]
impl TrashList for InMemoryTrashList {
    async fn put_in(
        &self,
        transaction: &mut Transaction,
        listed: &Listed,
        version: u64,
    ) -> Result<(), CatalogError> {
        let now = Kept {
            project: listed.project.clone(),
            version,
            in_the_trash: Some(InTheTrash {
                title: listed.title.clone(),
                deleted_by: listed.deleted_by.clone(),
                trashed_at: listed.trashed_at,
                until: listed.until,
                private: listed.private,
                taken_along: listed.taken_along,
                within: listed.within.clone(),
            }),
        };

        self.note(transaction, listed.kind, &listed.id, now).await
    }

    async fn take_out(
        &self,
        transaction: &mut Transaction,
        kind: Kind,
        id: &str,
        project: &ProjectLink,
        version: u64,
    ) -> Result<(), CatalogError> {
        let now = Kept {
            project: project.clone(),
            version,
            in_the_trash: None,
        };

        self.note(transaction, kind, id, now).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        kind: Kind,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, kind.as_str(), id, at)
            .await
            .map_err(CatalogError::backend)?;
        self.undo_on_rollback(transaction)?;
        self.write().remove(&(kind, id.to_owned()));

        Ok(())
    }

    async fn in_project(
        &self,
        project: &ProjectLink,
        viewer: Option<&AccountId>,
        after: Option<&After>,
        at_most: usize,
    ) -> Result<Vec<Listed>, CatalogError> {
        let mut listed: Vec<Listed> = self
            .read()
            .iter()
            .filter(|(_, kept)| &kept.project == project)
            .filter_map(|((kind, id), kept)| {
                let in_the_trash = kept.in_the_trash.as_ref()?;
                if in_the_trash.private && in_the_trash.deleted_by.as_ref() != viewer {
                    return None;
                }

                Some(Listed {
                    kind: *kind,
                    id: id.clone(),
                    project: kept.project.clone(),
                    title: in_the_trash.title.clone(),
                    deleted_by: in_the_trash.deleted_by.clone(),
                    trashed_at: in_the_trash.trashed_at,
                    until: in_the_trash.until,
                    private: in_the_trash.private,
                    taken_along: in_the_trash.taken_along,
                    within: in_the_trash.within.clone(),
                })
            })
            .collect();
        listed.sort_by(|one, other| {
            other
                .trashed_at
                .cmp(&one.trashed_at)
                .then_with(|| one.kind.as_str().cmp(other.kind.as_str()))
                .then_with(|| one.id.cmp(&other.id))
        });

        Ok(listed
            .into_iter()
            .filter(|listed| after.is_none_or(|after| comes_after(listed, after)))
            .take(at_most)
            .collect())
    }
}

fn comes_after(listed: &Listed, after: &After) -> bool {
    listed.trashed_at < after.trashed_at
        || (listed.trashed_at == after.trashed_at
            && (listed.kind.as_str(), listed.id.as_str())
                > (after.kind.as_str(), after.id.as_str()))
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryTrashList, InMemoryTombstones, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type List = InMemoryTrashList;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryTrashList::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn list(&self) -> &Self::List {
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
