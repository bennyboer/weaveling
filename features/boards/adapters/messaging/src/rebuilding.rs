use async_trait::async_trait;
use boards_core::BoardsCore;
use inbox::KeptHandler;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueBoardsListener;

/// The name the board catalog is rebuilt under.
pub const BOARD_CATALOG: &str = "board-catalog";

/// The shape of the board catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const BOARD_CATALOG_SHAPE: u32 = 0;

/// The board catalog rebuilt from the streams of the boards, with the ideas each board holds.
/// Only the refusals of `catalogue-board` are let go of once it finished.
/// Those of `index-pinned-ideas` stay, because taking them in again also lets go of ideas deleted meanwhile.
pub struct BoardCatalogRebuild {
    boards: BoardsCore,
}

impl BoardCatalogRebuild {
    pub fn new(boards: BoardsCore) -> Self {
        Self { boards }
    }
}

#[async_trait]
impl Rebuild for BoardCatalogRebuild {
    fn named(&self) -> &'static str {
        BOARD_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueBoardsListener::NAME]
    }

    fn shape(&self) -> u32 {
        BOARD_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.boards.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .boards
            .board_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .boards
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.boards.recatalogue(id).await?)
    }
}
