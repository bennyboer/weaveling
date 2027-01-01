use async_trait::async_trait;
use eventsourcing::Version;
use sqlx::migrate::Migrator;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::sqlite;

use crate::{KnownOutlines, OutlinedSection, OutlinesError};

const REMEMBER: &str = "
    INSERT INTO known_outlines (project, sections, version)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'outline' AND id = ?1)
    ON CONFLICT (project) DO UPDATE
    SET sections = excluded.sections, version = excluded.version
    WHERE known_outlines.version < excluded.version
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('outline', ?1, ?2)
    ON CONFLICT DO NOTHING
";

const FORGET: &str = "DELETE FROM known_outlines WHERE project = ?1";

const SECTIONS_OF: &str = "SELECT sections FROM known_outlines WHERE project = ?1";

const LEDGER: &str = "_sqlx_migrations_known_outlines";

/// The table of what is kept of the outlines, with a ledger of its own beside the feature's.
/// The tombstones' own migrations lay their table beside it.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// What a feature keeps of the works' outlines, stored on SQLite in the feature's own database.
/// Updates are written in the listener's transaction. Questions are read in the caller's transaction, or on the feature's own pool.
pub struct SqliteKnownOutlines {
    pool: SqlitePool,
}

impl SqliteKnownOutlines {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn counted(version: Version) -> Result<i64, OutlinesError> {
    i64::try_from(version.count()).map_err(OutlinesError::backend)
}

#[async_trait]
impl KnownOutlines for SqliteKnownOutlines {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &str,
        sections: &[OutlinedSection],
        version: Version,
    ) -> Result<bool, OutlinesError> {
        let kept = sqlx::query(REMEMBER)
            .bind(project)
            .bind(crate::kept::to_column(sections))
            .bind(counted(version)?)
            .execute(sqlite::connection(transaction).map_err(OutlinesError::backend)?)
            .await
            .map_err(OutlinesError::backend)?;

        Ok(kept.rows_affected() > 0)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), OutlinesError> {
        let connection = sqlite::connection(transaction).map_err(OutlinesError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(project)
            .bind(clock::in_microseconds(at))
            .execute(&mut *connection)
            .await
            .map_err(OutlinesError::backend)?;
        sqlx::query(FORGET)
            .bind(project)
            .execute(&mut *connection)
            .await
            .map_err(OutlinesError::backend)?;

        Ok(())
    }

    async fn sections_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<Option<Vec<OutlinedSection>>, OutlinesError> {
        let Some(row) = sqlx::query(SECTIONS_OF)
            .bind(project)
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(OutlinesError::backend)?)
            .await
            .map_err(OutlinesError::backend)?
        else {
            return Ok(None);
        };
        let sections: String = row.try_get("sections").map_err(OutlinesError::backend)?;

        crate::kept::read(&sections).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::SqliteFixture;
    use tombstones::{SqliteTombstones, Tombstones};
    use transactions::{SqliteTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct OnSqlite {
        fixture: SqliteFixture,
        store: SqliteKnownOutlines,
        tombstones: SqliteTombstones,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteKnownOutlines;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("known_outlines").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");
            tombstones::sqlite::migrations()
                .run(&pool)
                .await
                .expect("the tombstones should lay down beside it");

            Self {
                fixture,
                store: SqliteKnownOutlines::new(pool.clone()),
                tombstones: SqliteTombstones::new(pool.clone()),
                transactions: SqliteTransactions::new(pool),
            }
        }

        fn store(&self) -> &Self::Store {
            &self.store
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

    crate::conformance_tests!(OnSqlite);
}
