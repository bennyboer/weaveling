use async_trait::async_trait;
use eventsourcing::Version;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

use crate::columns;
use crate::{Block, BlockLink, KnownBlocks, KnownBlocksError};

const LEDGER: &str = "_sqlx_migrations_kept_blocks";

/// The table of the blocks kept, with a ledger of its own beside the feature's.
/// The tombstones' own migrations lay their table beside it.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

const REMEMBER: &str = "
    INSERT INTO kept_blocks
        (block, blocker_kind, blocker, subject_kind, subject, blocked_from, active, version)
    SELECT $1, $2, $3, $4, $5, $6, $7, $8
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'block' AND id = $1)
    ON CONFLICT (block) DO UPDATE SET
        blocker_kind = COALESCE(EXCLUDED.blocker_kind, kept_blocks.blocker_kind),
        blocker = COALESCE(EXCLUDED.blocker, kept_blocks.blocker),
        subject_kind = COALESCE(EXCLUDED.subject_kind, kept_blocks.subject_kind),
        subject = COALESCE(EXCLUDED.subject, kept_blocks.subject),
        blocked_from = COALESCE(EXCLUDED.blocked_from, kept_blocks.blocked_from),
        active = CASE WHEN EXCLUDED.version > kept_blocks.version
            THEN EXCLUDED.active ELSE kept_blocks.active END,
        version = GREATEST(EXCLUDED.version, kept_blocks.version)
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('block', $1, $2)
    ON CONFLICT DO NOTHING
";

const FORGET: &str = "DELETE FROM kept_blocks WHERE block = $1";

const IS_BLOCKED: &str = "
    SELECT EXISTS (
        SELECT 1 FROM kept_blocks
        WHERE blocker_kind = $1 AND blocker = $2
            AND subject_kind = $3 AND subject = $4
            AND blocked_from = $5 AND active
    )
";

/// The blocks a feature keeps a copy of, in PostgreSQL.
pub struct PostgresKnownBlocks {
    pool: PgPool,
}

impl PostgresKnownBlocks {
    pub fn new(pool: PgPool) -> Self {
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
            .execute(postgres::connection(transaction).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)?;

        Ok(())
    }
}

#[async_trait]
impl KnownBlocks for PostgresKnownBlocks {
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
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)?;
        sqlx::query(FORGET)
            .bind(id.as_str())
            .execute(postgres::connection(transaction).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)?;

        Ok(())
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
            .fetch_one(postgres::reader(within, &self.pool).map_err(KnownBlocksError::backend)?)
            .await
            .map_err(KnownBlocksError::backend)
    }
}

#[cfg(test)]
mod tests {
    use test_harness::PostgresFixture;
    use transactions::{PostgresTransactions, Transactions};

    use tombstones::{PostgresTombstones, Tombstones};

    use crate::suite::Workbench;

    use super::*;

    struct OnPostgres {
        fixture: PostgresFixture,
        transactions: PostgresTransactions,
        blocks: PostgresKnownBlocks,
        tombstones: PostgresTombstones,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Store = PostgresKnownBlocks;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool = fixture.create_schema("kept_blocks").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            tombstones::postgres::migrations()
                .run(&pool)
                .await
                .expect("the tombstones should lay down beside it");

            Self {
                fixture,
                transactions: PostgresTransactions::new(pool.clone()),
                blocks: PostgresKnownBlocks::new(pool.clone()),
                tombstones: PostgresTombstones::new(pool),
            }
        }

        fn store(&self) -> &PostgresKnownBlocks {
            &self.blocks
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::conformance_tests!(OnPostgres);
}
