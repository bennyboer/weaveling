use std::collections::HashSet;

use async_trait::async_trait;
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use transactions::Transaction;
use transactions::sqlite;

use crate::{KnownTrash, KnownTrashError};

const NOTE: &str = "
    INSERT INTO known_trash (kind, id, in_the_trash, version)
    SELECT ?1, ?2, ?3, ?4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = ?1 AND id = ?2)
    ON CONFLICT (kind, id) DO UPDATE
    SET in_the_trash = excluded.in_the_trash, version = excluded.version
    WHERE known_trash.version < excluded.version
";

const IN_THE_TRASH_AMONG: &str = "
    SELECT id FROM known_trash
    WHERE kind = ?1 AND in_the_trash AND id IN (SELECT value FROM json_each(?2))
";

const FORGET: &str = "DELETE FROM known_trash WHERE kind = ?1 AND id = ?2";

const LEDGER: &str = "_sqlx_migrations_trash_support";

/// The table of what was heard lies in the trash, with a ledger of its own beside the feature's.
/// It needs the feature's `tombstones` table beside it.
pub fn migrations() -> Migrator {
    let mut hearing = sqlx::migrate!("./migrations/sqlite");
    hearing.dangerous_set_table_name(LEDGER);

    hearing
}

/// What a feature heard lies in the trash, stored on SQLite in the feature's own database.
/// It is noted in the caller's transaction. Questions are read in the caller's transaction, or on the feature's own pool.
pub struct SqliteKnownTrash {
    pool: SqlitePool,
}

impl SqliteKnownTrash {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl KnownTrash for SqliteKnownTrash {
    async fn note(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        in_the_trash: bool,
        version: u64,
    ) -> Result<bool, KnownTrashError> {
        let noted = sqlx::query(NOTE)
            .bind(kind)
            .bind(id)
            .bind(in_the_trash)
            .bind(i64::try_from(version).map_err(KnownTrashError::backend)?)
            .execute(sqlite::connection(transaction).map_err(KnownTrashError::backend)?)
            .await
            .map_err(KnownTrashError::backend)?;

        Ok(noted.rows_affected() > 0)
    }

    async fn in_the_trash_among(
        &self,
        within: Option<&mut Transaction>,
        kind: &str,
        ids: &[&str],
    ) -> Result<HashSet<String>, KnownTrashError> {
        let ids = serde_json::to_string(ids).map_err(KnownTrashError::backend)?;
        let asked = sqlx::query_scalar(IN_THE_TRASH_AMONG).bind(kind).bind(ids);
        let found: Vec<String> = match within {
            Some(transaction) => {
                asked
                    .fetch_all(sqlite::connection(transaction).map_err(KnownTrashError::backend)?)
                    .await
            }
            None => asked.fetch_all(&self.pool).await,
        }
        .map_err(KnownTrashError::backend)?;

        Ok(found.into_iter().collect())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
    ) -> Result<(), KnownTrashError> {
        sqlx::query(FORGET)
            .bind(kind)
            .bind(id)
            .execute(sqlite::connection(transaction).map_err(KnownTrashError::backend)?)
            .await
            .map_err(KnownTrashError::backend)?;

        Ok(())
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
        store: SqliteKnownTrash,
        tombstones: SqliteTombstones,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteKnownTrash;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("known_trash").await;
            for migrations in [tombstones::sqlite::migrations(), migrations()] {
                migrations
                    .run(&pool)
                    .await
                    .expect("the schema should lay down in an empty namespace");
            }

            Self {
                fixture,
                store: SqliteKnownTrash::new(pool.clone()),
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
