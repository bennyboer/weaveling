use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::board::{Board, IdeaLink, ProjectLink};
use crate::id::BoardId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardSummary {
    pub id: BoardId,
    pub project: ProjectLink,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the catalog of boards could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: none.
/// `board_summaries` keeps each board's project.
/// `board_ideas` keeps which ideas each board holds.
/// The tombstones of what is gone, of kinds `board` and `idea`, are laid in the shared `tombstones` table.
/// Kept to find a project's board, and the boards that hold an idea.
/// Cleaned up: `catalogue-board` forgets a discarded board and leaves a tombstone.
/// `forget-old-board-tombstones` forgets tombstones after a while.
#[async_trait]
pub trait BoardCatalog: Send + Sync {
    /// Keeps a board's summary, unless its tombstone is laid.
    /// A summary kept already is written again, so a rebuild mends what went wrong.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &BoardSummary,
    ) -> Result<(), CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        board: &BoardId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<BoardSummary>, CatalogError>;

    /// The ids of every board kept, by its summary or by the ideas it holds, that come after `after`,
    /// at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<BoardId>,
        at_most: usize,
    ) -> Result<Vec<BoardId>, CatalogError>;

    /// How many boards are kept, by their summary or by the ideas they hold.
    async fn count(&self) -> Result<u64, CatalogError>;

    async fn holds(
        &self,
        transaction: &mut Transaction,
        board: BoardId,
        ideas: &[IdeaLink],
    ) -> Result<(), CatalogError>;

    async fn boards_holding(
        &self,
        transaction: &mut Transaction,
        idea: &IdeaLink,
    ) -> Result<Vec<BoardId>, CatalogError>;

    async fn lay_tombstone(
        &self,
        transaction: &mut Transaction,
        idea: &IdeaLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn held_though_tombstoned(
        &self,
        transaction: &mut Transaction,
        board: BoardId,
    ) -> Result<Vec<IdeaLink>, CatalogError>;
}

impl BoardSummary {
    pub fn of(id: BoardId, board: &Board) -> Self {
        Self {
            id,
            project: board.project().clone(),
        }
    }
}
