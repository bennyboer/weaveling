use async_trait::async_trait;
use email::AddressDigest;
use eventsourcing::Version;
use guests_core::{BlockLink, CatalogError, MailBlocks};
use sqlx::SqlitePool;
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite::connection;

const REMEMBER: &str = "
    INSERT INTO mail_blocks (block, address, active, version)
    SELECT ?1, ?2, ?3, ?4
    WHERE NOT EXISTS (SELECT 1 FROM mail_block_tombstones WHERE block = ?1)
    ON CONFLICT (block) DO UPDATE SET
        address = COALESCE(excluded.address, mail_blocks.address),
        active = CASE WHEN excluded.version > mail_blocks.version
            THEN excluded.active ELSE mail_blocks.active END,
        version = max(excluded.version, mail_blocks.version)
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO mail_block_tombstones (block, laid_at) VALUES (?1, ?2)
    ON CONFLICT DO NOTHING
";

const FORGET: &str = "DELETE FROM mail_blocks WHERE block = ?1";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM mail_block_tombstones WHERE block IN (
        SELECT block FROM mail_block_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, block
        LIMIT ?2
    )
";

const BLOCKS_MAIL: &str = "
    SELECT EXISTS (SELECT 1 FROM mail_blocks WHERE address = ?1 AND active = 1)
";

/// The addresses that block mail from the instance, on SQLite.
pub struct SqliteMailBlocks {
    pool: SqlitePool,
}

impl SqliteMailBlocks {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Keeps the block as told at the version given; a block lifted tells nothing of whose it is.
    async fn settle(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        address: Option<&AddressDigest>,
        active: bool,
        version: Version,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER)
            .bind(id.as_str())
            .bind(address.map(AddressDigest::as_str))
            .bind(active)
            .bind(i64::try_from(version.count()).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}

#[async_trait]
impl MailBlocks for SqliteMailBlocks {
    async fn remember_blocked(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        address: &AddressDigest,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.settle(transaction, id, Some(address), true, version)
            .await
    }

    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), CatalogError> {
        self.settle(transaction, id, None, false, version).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let connection = connection(transaction).map_err(CatalogError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(id.as_str())
            .bind(at)
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(id.as_str())
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn blocks_mail(&self, address: &AddressDigest) -> Result<bool, CatalogError> {
        sqlx::query_scalar(BLOCKS_MAIL)
            .bind(address.as_str())
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)
    }
}

#[cfg(test)]
mod tests {
    use test_harness::SqliteFixture;
    use transacting::{SqliteTransactions, Transactions};

    use crate::mail_blocks_suite::Workbench;
    use crate::sqlite;

    use super::*;

    struct OnSqlite {
        fixture: SqliteFixture,
        transactions: SqliteTransactions,
        blocks: SqliteMailBlocks,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteMailBlocks;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool = fixture.create_database("guests").await;
            sqlite::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                transactions: SqliteTransactions::new(pool.clone()),
                blocks: SqliteMailBlocks::new(pool),
            }
        }

        fn store(&self) -> &SqliteMailBlocks {
            &self.blocks
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::mail_blocks_suite::mail_blocks_conformance_tests!(OnSqlite);
}
