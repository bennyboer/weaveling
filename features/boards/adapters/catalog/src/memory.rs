use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use boards_core::{BoardCatalog, BoardId, BoardSummary, CatalogError, IdeaLink, ProjectLink};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

type Listed = HashMap<BoardId, BoardSummary>;

#[derive(Debug, Clone, Default)]
struct Pins {
    by_board: HashMap<BoardId, Vec<IdeaLink>>,
    by_idea: HashMap<IdeaLink, BTreeSet<BoardId>>,
}

#[derive(Debug)]
pub struct InMemoryBoardCatalog {
    tombstones: InMemoryTombstones,
    listed: Arc<RwLock<Listed>>,
    pins: Arc<RwLock<Pins>>,
}

impl InMemoryBoardCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            tombstones,
            listed: Arc::default(),
            pins: Arc::default(),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Listed> {
        self.listed.read().expect("board catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Listed> {
        self.listed.write().expect("board catalog lock poisoned")
    }

    fn read_pins(&self) -> RwLockReadGuard<'_, Pins> {
        self.pins.read().expect("board catalog lock poisoned")
    }

    fn write_pins(&self) -> RwLockWriteGuard<'_, Pins> {
        self.pins.write().expect("board catalog lock poisoned")
    }

    fn kept(&self) -> HashSet<BoardId> {
        let mut kept: HashSet<BoardId> = self.read().keys().copied().collect();
        kept.extend(
            self.read_pins()
                .by_board
                .iter()
                .filter(|(_, held)| !held.is_empty())
                .map(|(board, _)| *board),
        );

        kept
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let listed = self
            .listed
            .read()
            .expect("board catalog lock poisoned")
            .clone();
        let pins = self
            .pins
            .read()
            .expect("board catalog lock poisoned")
            .clone();
        let into_listed = self.listed.clone();
        let into_pins = self.pins.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_listed.write().expect("board catalog lock poisoned") = listed;
            *into_pins.write().expect("board catalog lock poisoned") = pins;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl BoardCatalog for InMemoryBoardCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &BoardSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if self
            .tombstones
            .is_laid(
                Some(transaction),
                crate::BOARD_TOMBSTONE_KIND,
                &summary.id.to_string(),
            )
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        self.write().insert(summary.id, summary.clone());

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        board: &BoardId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(
                transaction,
                crate::BOARD_TOMBSTONE_KIND,
                &board.to_string(),
                at,
            )
            .await
            .map_err(CatalogError::backend)?;
        self.write().remove(board);
        self.holds(transaction, *board, &[]).await?;

        Ok(())
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<BoardSummary>, CatalogError> {
        let mut found: Vec<BoardSummary> = self
            .read()
            .values()
            .filter(|summary| &summary.project == project)
            .cloned()
            .collect();
        found.sort_by_key(|summary| summary.id);

        Ok(found)
    }

    async fn ids_after(
        &self,
        after: Option<BoardId>,
        at_most: usize,
    ) -> Result<Vec<BoardId>, CatalogError> {
        let mut found: Vec<BoardId> = self
            .kept()
            .into_iter()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(BoardId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.kept().len() as u64)
    }

    async fn holds(
        &self,
        transaction: &mut Transaction,
        board: BoardId,
        ideas: &[IdeaLink],
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut pins = self.write_pins();
        let arriving: HashSet<&IdeaLink> = ideas.iter().collect();
        let left_behind = pins
            .by_board
            .insert(board, ideas.to_vec())
            .unwrap_or_default();

        for gone in left_behind.iter().filter(|idea| !arriving.contains(idea)) {
            let Some(holding) = pins.by_idea.get_mut(gone) else {
                continue;
            };
            holding.remove(&board);

            if holding.is_empty() {
                pins.by_idea.remove(gone);
            }
        }

        for held in ideas {
            pins.by_idea.entry(held.clone()).or_default().insert(board);
        }

        Ok(())
    }

    async fn boards_holding(
        &self,
        _transaction: &mut Transaction,
        idea: &IdeaLink,
    ) -> Result<Vec<BoardId>, CatalogError> {
        Ok(self
            .read_pins()
            .by_idea
            .get(idea)
            .map(|holding| holding.iter().copied().collect())
            .unwrap_or_default())
    }

    async fn lay_tombstone(
        &self,
        transaction: &mut Transaction,
        idea: &IdeaLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, crate::IDEA_TOMBSTONE_KIND, idea.as_str(), at)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn held_though_tombstoned(
        &self,
        transaction: &mut Transaction,
        board: BoardId,
    ) -> Result<Vec<IdeaLink>, CatalogError> {
        let held: Vec<IdeaLink> = self
            .read_pins()
            .by_board
            .get(&board)
            .cloned()
            .unwrap_or_default();
        let asked: Vec<&str> = held.iter().map(IdeaLink::as_str).collect();
        let laid = self
            .tombstones
            .laid_among(Some(transaction), crate::IDEA_TOMBSTONE_KIND, &asked)
            .await
            .map_err(CatalogError::backend)?;
        let mut found: Vec<IdeaLink> = held
            .into_iter()
            .filter(|idea| laid.contains(idea.as_str()))
            .collect();
        found.sort_by(|one, other| one.as_str().cmp(other.as_str()));

        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use transactions::{InMemoryTransactions, Transactions};

    use crate::suite::Workbench;

    struct InMemory(
        InMemoryBoardCatalog,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryBoardCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryBoardCatalog::new(tombstones.clone()),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
