use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

use crate::{
    KnownReadingCopies, Opening, ReadingCopiesError, ReadingCopyNames, ReadingCopyOpenings,
};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone)]
struct Row {
    project: String,
    name: Option<(String, Version)>,
    opening: Option<(Option<OffsetDateTime>, Version)>,
}

impl Row {
    fn of(project: &str) -> Self {
        Self {
            project: project.to_owned(),
            name: None,
            opening: None,
        }
    }
}

type Rows = HashMap<String, Row>;

/// What a feature keeps of the reading copies, in memory.
/// What a transaction wrote is undone when it rolls back.
#[derive(Debug)]
pub struct InMemoryKnownReadingCopies {
    rows: Arc<RwLock<Rows>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownReadingCopies {
    /// Keeps the reading copies in memory, and lays their tombstones among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            rows: Arc::default(),
            tombstones,
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Rows> {
        self.rows
            .read()
            .expect("known reading copies lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Rows> {
        self.rows
            .write()
            .expect("known reading copies lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), ReadingCopiesError> {
        let rows = self.read().clone();
        let into_rows = self.rows.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_rows
                .write()
                .expect("known reading copies lock poisoned") = rows;
        })
        .map_err(ReadingCopiesError::backend)
    }

    async fn is_forgotten(&self, copy: &str) -> Result<bool, ReadingCopiesError> {
        self.tombstones
            .is_laid(None, crate::TOMBSTONE_KIND, copy)
            .await
            .map_err(ReadingCopiesError::backend)
    }
}

#[async_trait]
impl KnownReadingCopies for InMemoryKnownReadingCopies {
    async fn remember_opening(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        project: &str,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), ReadingCopiesError> {
        self.undo_on_rollback(transaction)?;
        if self.is_forgotten(copy).await? {
            return Ok(());
        }

        let mut rows = self.write();
        let row = rows
            .entry(copy.to_owned())
            .or_insert_with(|| Row::of(project));
        if row.opening.is_none_or(|(_, kept)| kept < version) {
            row.opening = Some((open_until, version));
        }

        Ok(())
    }

    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), ReadingCopiesError> {
        self.undo_on_rollback(transaction)?;
        if self.is_forgotten(copy).await? {
            return Ok(());
        }

        let mut rows = self.write();
        let row = rows
            .entry(copy.to_owned())
            .or_insert_with(|| Row::of(project));
        if row.name.as_ref().is_none_or(|(_, kept)| *kept < version) {
            row.name = Some((name.to_owned(), version));
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        at: OffsetDateTime,
    ) -> Result<(), ReadingCopiesError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, copy, at)
            .await
            .map_err(ReadingCopiesError::backend)?;
        self.write().remove(copy);

        Ok(())
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashSet<String>, ReadingCopiesError> {
        self.tombstones
            .laid_among(within, crate::TOMBSTONE_KIND, copies)
            .await
            .map_err(ReadingCopiesError::backend)
    }
}

#[async_trait]
impl ReadingCopyOpenings for InMemoryKnownReadingCopies {
    async fn openings_of(
        &self,
        _within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashMap<String, Opening>, ReadingCopiesError> {
        let rows = self.read();

        Ok(copies
            .iter()
            .filter_map(|copy| {
                let row = rows.get(*copy)?;
                let (open_until, _) = row.opening?;

                Some((
                    (*copy).to_owned(),
                    Opening {
                        project: row.project.clone(),
                        open_until,
                    },
                ))
            })
            .collect())
    }

    async fn closed_before(
        &self,
        _within: Option<&mut Transaction>,
        before: OffsetDateTime,
    ) -> Result<Vec<String>, ReadingCopiesError> {
        let rows = self.read();
        let mut closed: Vec<(OffsetDateTime, &String)> = rows
            .iter()
            .filter_map(|(copy, row)| {
                let (open_until, _) = row.opening?;
                let open_until = open_until.filter(|until| *until < before)?;

                Some((open_until, copy))
            })
            .collect();
        closed.sort();

        Ok(closed.into_iter().map(|(_, copy)| copy.clone()).collect())
    }
}

#[async_trait]
impl ReadingCopyNames for InMemoryKnownReadingCopies {
    async fn names_of(
        &self,
        _within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashMap<String, String>, ReadingCopiesError> {
        let rows = self.read();

        Ok(copies
            .iter()
            .filter_map(|copy| {
                let (name, _) = rows.get(*copy)?.name.clone()?;

                Some(((*copy).to_owned(), name))
            })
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
        InMemoryKnownReadingCopies,
        InMemoryTombstones,
        InMemoryTransactions,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryKnownReadingCopies;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownReadingCopies::new(tombstones.clone()),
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
