use async_trait::async_trait;
use boards_core::{BoardCatalog, BoardId, BoardSummary, CatalogError, IdeaLink, ProjectLink};
use sqlx::migrate::Migrator;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;
use transactions::postgres;

const REMEMBER: &str = "
    INSERT INTO board_summaries (board, project)
    SELECT $1, $2
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'board' AND id = $1)
    ON CONFLICT (board) DO UPDATE SET project = EXCLUDED.project
";

const FORGET: &str = "DELETE FROM board_summaries WHERE board = $1";

const IN_PROJECT: &str = "
    SELECT board, project
    FROM board_summaries
    WHERE project = $1
    ORDER BY board
";

const IDS_AFTER: &str = "
    SELECT board FROM board_summaries WHERE board > $1
    UNION
    SELECT board FROM board_ideas WHERE board > $1
    ORDER BY board
    LIMIT $2
";

const COUNT: &str = "
    SELECT count(*) FROM (SELECT board FROM board_summaries UNION SELECT board FROM board_ideas) kept
";

const LET_GO: &str = "DELETE FROM board_ideas WHERE board = $1";

const HOLD: &str = "
    INSERT INTO board_ideas (board, idea)
    SELECT $1, held
    FROM unnest($2::text[]) AS held
    ON CONFLICT DO NOTHING
";

const HOLDING: &str = "SELECT board FROM board_ideas WHERE idea = $1 ORDER BY board";

const HELD_THOUGH_TOMBSTONED: &str = "
    SELECT held.idea
    FROM board_ideas held
    JOIN tombstones tombstone ON tombstone.kind = 'idea' AND tombstone.id = held.idea
    WHERE held.board = $1
    ORDER BY held.idea
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

pub struct PostgresBoardCatalog {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresBoardCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
    }
}

#[async_trait]
impl BoardCatalog for PostgresBoardCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &BoardSummary,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(summary.project.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        board: &BoardId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(
                transaction,
                crate::BOARD_TOMBSTONE_KIND,
                &board.to_string(),
                at,
            )
            .await
            .map_err(CatalogError::backend)?;

        sqlx::query(FORGET)
            .bind(board.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        sqlx::query(LET_GO)
            .bind(board.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<BoardSummary>, CatalogError> {
        let found = sqlx::query(IN_PROJECT)
            .bind(project.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|row| {
                let board: String = row.try_get("board").map_err(CatalogError::backend)?;
                let project: String = row.try_get("project").map_err(CatalogError::backend)?;

                Ok(BoardSummary {
                    id: board.parse().map_err(CatalogError::backend)?,
                    project: ProjectLink::from(project.as_str()),
                })
            })
            .collect()
    }

    async fn ids_after(
        &self,
        after: Option<BoardId>,
        at_most: usize,
    ) -> Result<Vec<BoardId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|board| board.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }

    async fn holds(
        &self,
        transaction: &mut Transaction,
        board: BoardId,
        ideas: &[IdeaLink],
    ) -> Result<(), CatalogError> {
        let held: Vec<String> = ideas.iter().map(ToString::to_string).collect();

        sqlx::query(LET_GO)
            .bind(board.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        sqlx::query(HOLD)
            .bind(board.to_string())
            .bind(&held)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn boards_holding(
        &self,
        transaction: &mut Transaction,
        idea: &IdeaLink,
    ) -> Result<Vec<BoardId>, CatalogError> {
        let found = sqlx::query(HOLDING)
            .bind(idea.to_string())
            .fetch_all(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|row| {
                let board: String = row.try_get("board").map_err(CatalogError::backend)?;

                board.parse().map_err(CatalogError::backend)
            })
            .collect()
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
        let found = sqlx::query(HELD_THOUGH_TOMBSTONED)
            .bind(board.to_string())
            .fetch_all(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|row| {
                let idea: String = row.try_get("idea").map_err(CatalogError::backend)?;

                Ok(IdeaLink::from(idea.as_str()))
            })
            .collect()
    }
}
