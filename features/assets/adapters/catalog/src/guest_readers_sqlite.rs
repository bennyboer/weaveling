use assets_core::{CatalogError, GuestReaders, ReadingCopyLink};
use async_trait::async_trait;
use eventsourcing::GuestId;
use sqlx::Row;
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite::connection;

use crate::written::unreachable;

const JOINED: &str = "
    INSERT INTO guest_readers (guest, copy)
    SELECT ?1, ?2
    WHERE NOT EXISTS (SELECT 1 FROM gone_reading_copies WHERE copy = ?2)
    ON CONFLICT (guest) DO NOTHING
";

const COPY_OF: &str = "SELECT copy FROM guest_readers WHERE guest = ?1";

const FORGET_READERS: &str = "DELETE FROM guest_readers WHERE copy = ?1";

const LAY_TOMBSTONE: &str =
    "INSERT INTO gone_reading_copies (copy, gone_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM gone_reading_copies WHERE copy IN (
        SELECT copy FROM gone_reading_copies
        WHERE gone_at < ?1
        ORDER BY gone_at, copy
        LIMIT ?2
    )
";

/// Which reading copy each guest joined, on SQLite, next to the assets.
#[derive(Debug, Default)]
pub struct SqliteGuestReaders;

impl SqliteGuestReaders {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl GuestReaders for SqliteGuestReaders {
    async fn joined(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        sqlx::query(JOINED)
            .bind(guest.as_str())
            .bind(copy.as_str())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn copy_of(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
    ) -> Result<Option<ReadingCopyLink>, CatalogError> {
        let Some(row) = sqlx::query(COPY_OF)
            .bind(guest.as_str())
            .fetch_optional(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
        else {
            return Ok(None);
        };
        let copy: String = row.try_get("copy").map_err(unreachable)?;

        Ok(Some(ReadingCopyLink::from(copy.as_str())))
    }

    async fn copy_deleted(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_READERS)
            .bind(copy.as_str())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(copy.as_str())
            .bind(clock::text::written(at))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(clock::text::written(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use sqlx::SqlitePool;
    use test_harness::SqliteFixture;
    use transacting::{SqliteTransactions, Transactions};

    use super::*;
    use crate::guest_readers_suite::Workbench;
    use crate::sqlite;

    struct OnSqlite {
        fixture: SqliteFixture,
        store: SqliteGuestReaders,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteGuestReaders;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("assets").await;
            sqlite::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                store: SqliteGuestReaders::new(),
                transactions: SqliteTransactions::new(pool),
            }
        }

        fn store(&self) -> &Self::Store {
            &self.store
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::guest_readers_conformance_tests!(OnSqlite);
}
