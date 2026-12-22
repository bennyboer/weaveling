use async_trait::async_trait;
use eventsourcing::Version;
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::columns;
use crate::{Block, BlockLink, KnownBlocks, KnownBlocksError};

const LEDGER: &str = "_sqlx_migrations_kept_blocks";

/// The tables of the blocks kept, with a ledger of their own beside the feature's.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

const REMEMBER: &str = "
    INSERT INTO kept_blocks
        (block, blocker_kind, blocker, subject_kind, subject, blocked_from, active, version)
    SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8
    WHERE NOT EXISTS (SELECT 1 FROM kept_block_tombstones WHERE block = ?1)
    ON CONFLICT (block) DO UPDATE SET
        blocker_kind = COALESCE(excluded.blocker_kind, kept_blocks.blocker_kind),
        blocker = COALESCE(excluded.blocker, kept_blocks.blocker),
        subject_kind = COALESCE(excluded.subject_kind, kept_blocks.subject_kind),
        subject = COALESCE(excluded.subject, kept_blocks.subject),
        blocked_from = COALESCE(excluded.blocked_from, kept_blocks.blocked_from),
        active = CASE WHEN excluded.version > kept_blocks.version
            THEN excluded.active ELSE kept_blocks.active END,
        version = max(excluded.version, kept_blocks.version)
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO kept_block_tombstones (block, laid_at) VALUES (?1, ?2)
    ON CONFLICT DO NOTHING
";

const FORGET: &str = "DELETE FROM kept_blocks WHERE block = ?1";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM kept_block_tombstones WHERE block IN (
        SELECT block FROM kept_block_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, block
        LIMIT ?2
    )
";

const IS_BLOCKED: &str = "
    SELECT EXISTS (
        SELECT 1 FROM kept_blocks
        WHERE blocker_kind = ?1 AND blocker = ?2
            AND subject_kind = ?3 AND subject = ?4
            AND blocked_from = ?5 AND active = 1
    )
";

/// The blocks a feature keeps a copy of, in SQLite.
pub struct SqliteKnownBlocks {
    pool: SqlitePool,
}

impl SqliteKnownBlocks {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Keeps the block as told at the version given; a block lifted tells nothing of what it is.
    async fn settle(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        block: Option<&Block>,
        active: bool,
        version: Version,
    ) -> Result<(), KnownBlocksError> {
        let blocker = block.map(|block| columns::to_blocker_columns(&block.by));
        let subject = block.map(|block| columns::to_subject_columns(&block.subject));
        sqlx::query(REMEMBER)
            .bind(id.as_str())
            .bind(blocker.map(|(kind, _)| kind))
            .bind(blocker.map(|(_, id)| id))
            .bind(subject.map(|(kind, _)| kind))
            .bind(subject.map(|(_, id)| id))
            .bind(block.map(|block| columns::to_from_column(block.from)))
            .bind(active)
            .bind(i64::try_from(version.count()).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)?;

        Ok(())
    }
}

#[async_trait]
impl KnownBlocks for SqliteKnownBlocks {
    async fn remember_blocked(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        block: &Block,
        version: Version,
    ) -> Result<(), KnownBlocksError> {
        self.settle(transaction, id, Some(block), true, version)
            .await
    }

    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), KnownBlocksError> {
        self.settle(transaction, id, None, false, version).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), KnownBlocksError> {
        sqlx::query(LAY_TOMBSTONE)
            .bind(id.as_str())
            .bind(clock::text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)?;
        sqlx::query(FORGET)
            .bind(id.as_str())
            .execute(sqlite::connection(transaction).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, KnownBlocksError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(clock::text::to_text(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)?
            .rows_affected())
    }

    async fn is_blocked(
        &self,
        within: Option<&mut Transaction>,
        block: &Block,
    ) -> Result<bool, KnownBlocksError> {
        let (blocker_kind, blocker) = columns::to_blocker_columns(&block.by);
        let (subject_kind, subject) = columns::to_subject_columns(&block.subject);
        sqlx::query_scalar(IS_BLOCKED)
            .bind(blocker_kind)
            .bind(blocker)
            .bind(subject_kind)
            .bind(subject)
            .bind(columns::to_from_column(block.from))
            .fetch_one(sqlite::reader(within, &self.pool).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)
    }
}

#[cfg(test)]
mod tests {
    use test_harness::SqliteFixture;
    use transacting::{SqliteTransactions, Transactions};

    use crate::suite::Workbench;

    use super::*;

    struct OnSqlite {
        fixture: SqliteFixture,
        transactions: SqliteTransactions,
        blocks: SqliteKnownBlocks,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteKnownBlocks;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool = fixture.create_database("kept_blocks").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                transactions: SqliteTransactions::new(pool.clone()),
                blocks: SqliteKnownBlocks::new(pool),
            }
        }

        fn store(&self) -> &SqliteKnownBlocks {
            &self.blocks
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::conformance_tests!(OnSqlite);
}
