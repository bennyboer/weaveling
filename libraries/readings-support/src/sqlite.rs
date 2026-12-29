use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use eventsourcing::Version;
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::sqlite;

use crate::{
    KnownReadingCopies, Opening, ReadingCopiesError, ReadingCopyNames, ReadingCopyOpenings,
};

const REMEMBER_OPENING: &str = "
    INSERT INTO known_reading_copies (copy, project, open_until, open_version)
    SELECT ?1, ?2, ?3, ?4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'reading-copy' AND id = ?1)
    ON CONFLICT (copy) DO UPDATE
    SET open_until = excluded.open_until, open_version = excluded.open_version
    WHERE known_reading_copies.open_version IS NULL
       OR known_reading_copies.open_version < excluded.open_version
";

const REMEMBER_NAME: &str = "
    INSERT INTO known_reading_copies (copy, project, name, name_version)
    SELECT ?1, ?2, ?3, ?4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'reading-copy' AND id = ?1)
    ON CONFLICT (copy) DO UPDATE
    SET name = excluded.name, name_version = excluded.name_version
    WHERE known_reading_copies.name_version IS NULL
       OR known_reading_copies.name_version < excluded.name_version
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('reading-copy', ?1, ?2)
    ON CONFLICT DO NOTHING
";

const FORGET: &str = "DELETE FROM known_reading_copies WHERE copy = ?1";

const DELETED_AMONG: &str = "
    SELECT id FROM tombstones
    WHERE kind = 'reading-copy' AND id IN (SELECT value FROM json_each(?1))
";

const OPENINGS_OF: &str = "
    SELECT copy, project, open_until FROM known_reading_copies
    WHERE copy IN (SELECT value FROM json_each(?1)) AND open_version IS NOT NULL
";

const CLOSED_BEFORE: &str = "
    SELECT copy FROM known_reading_copies
    WHERE open_version IS NOT NULL AND open_until IS NOT NULL AND open_until < ?1
    ORDER BY open_until, copy
";

const NAMES_OF: &str = "
    SELECT copy, name FROM known_reading_copies
    WHERE copy IN (SELECT value FROM json_each(?1)) AND name IS NOT NULL
";

const LEDGER: &str = "_sqlx_migrations_known_reading_copies";

/// The table of what is kept of the reading copies, with a ledger of its own beside the feature's.
/// The tombstones' own migrations lay their table beside it.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// What a feature keeps of the reading copies, stored on SQLite in the feature's own database.
/// Updates are written in the listener's transaction. Questions are read in the caller's transaction, or on the feature's own pool.
pub struct SqliteKnownReadingCopies {
    pool: SqlitePool,
}

impl SqliteKnownReadingCopies {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

/// The copies asked for, as the statements take them.
fn asked(copies: &[&str]) -> String {
    serde_json::to_string(copies).expect("copies are plain data")
}

fn counted(version: Version) -> Result<i64, ReadingCopiesError> {
    i64::try_from(version.count()).map_err(ReadingCopiesError::backend)
}

fn opening_from(row: &SqliteRow) -> Result<(String, Opening), ReadingCopiesError> {
    let copy: String = row.try_get("copy").map_err(ReadingCopiesError::backend)?;
    let project: String = row
        .try_get("project")
        .map_err(ReadingCopiesError::backend)?;
    let open_until: Option<i64> = row
        .try_get("open_until")
        .map_err(ReadingCopiesError::backend)?;
    let open_until = open_until
        .map(|stored| {
            clock::from_microseconds(stored).ok_or_else(|| ReadingCopiesError::no_moment(stored))
        })
        .transpose()?;

    Ok((
        copy,
        Opening {
            project,
            open_until,
        },
    ))
}

#[async_trait]
impl KnownReadingCopies for SqliteKnownReadingCopies {
    async fn remember_opening(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        project: &str,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), ReadingCopiesError> {
        sqlx::query(REMEMBER_OPENING)
            .bind(copy)
            .bind(project)
            .bind(open_until.map(clock::in_microseconds))
            .bind(counted(version)?)
            .execute(sqlite::connection(transaction).map_err(ReadingCopiesError::backend)?)
            .await
            .map_err(ReadingCopiesError::backend)?;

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
        sqlx::query(REMEMBER_NAME)
            .bind(copy)
            .bind(project)
            .bind(name)
            .bind(counted(version)?)
            .execute(sqlite::connection(transaction).map_err(ReadingCopiesError::backend)?)
            .await
            .map_err(ReadingCopiesError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &str,
        at: OffsetDateTime,
    ) -> Result<(), ReadingCopiesError> {
        let connection = sqlite::connection(transaction).map_err(ReadingCopiesError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(copy)
            .bind(clock::in_microseconds(at))
            .execute(&mut *connection)
            .await
            .map_err(ReadingCopiesError::backend)?;
        sqlx::query(FORGET)
            .bind(copy)
            .execute(&mut *connection)
            .await
            .map_err(ReadingCopiesError::backend)?;

        Ok(())
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashSet<String>, ReadingCopiesError> {
        Ok(sqlx::query_scalar::<_, String>(DELETED_AMONG)
            .bind(asked(copies))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(ReadingCopiesError::backend)?)
            .await
            .map_err(ReadingCopiesError::backend)?
            .into_iter()
            .collect())
    }
}

#[async_trait]
impl ReadingCopyOpenings for SqliteKnownReadingCopies {
    async fn openings_of(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashMap<String, Opening>, ReadingCopiesError> {
        sqlx::query(OPENINGS_OF)
            .bind(asked(copies))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(ReadingCopiesError::backend)?)
            .await
            .map_err(ReadingCopiesError::backend)?
            .iter()
            .map(crate::sqlite::opening_from)
            .collect()
    }

    async fn closed_before(
        &self,
        within: Option<&mut Transaction>,
        before: OffsetDateTime,
    ) -> Result<Vec<String>, ReadingCopiesError> {
        sqlx::query_scalar::<_, String>(CLOSED_BEFORE)
            .bind(clock::in_microseconds(before))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(ReadingCopiesError::backend)?)
            .await
            .map_err(ReadingCopiesError::backend)
    }
}

#[async_trait]
impl ReadingCopyNames for SqliteKnownReadingCopies {
    async fn names_of(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashMap<String, String>, ReadingCopiesError> {
        sqlx::query(NAMES_OF)
            .bind(asked(copies))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(ReadingCopiesError::backend)?)
            .await
            .map_err(ReadingCopiesError::backend)?
            .iter()
            .map(|row| {
                let copy: String = row.try_get("copy").map_err(ReadingCopiesError::backend)?;
                let name: String = row.try_get("name").map_err(ReadingCopiesError::backend)?;

                Ok((copy, name))
            })
            .collect()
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
        store: SqliteKnownReadingCopies,
        tombstones: SqliteTombstones,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteKnownReadingCopies;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("known_reading_copies").await;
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
                store: SqliteKnownReadingCopies::new(pool.clone()),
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
