use std::collections::HashSet;

use async_trait::async_trait;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

use crate::{Tombstones, TombstonesError};

const LAY: &str =
    "INSERT INTO tombstones (kind, id, laid_at) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING";

const LAY_AGAIN: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ($1, $2, $3)
    ON CONFLICT (kind, id) DO UPDATE SET laid_at = GREATEST(tombstones.laid_at, excluded.laid_at)
";

const LAID_AMONG: &str = "SELECT id FROM tombstones WHERE kind = $1 AND id = ANY($2)";

const LAID_AT: &str = "SELECT laid_at FROM tombstones WHERE kind = $1 AND id = $2";

const FORGET_LAID_BEFORE: &str = "
    DELETE FROM tombstones WHERE (kind, id) IN (
        SELECT kind, id FROM tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, kind, id
        LIMIT $2
    )
";

const LEDGER: &str = "_sqlx_migrations_tombstones";

/// The table of the tombstones, with a ledger of its own beside the feature's.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// The tombstones a feature lays, stored on PostgreSQL in the feature's own database.
/// They are laid in the caller's transaction. Questions are read in the caller's transaction, or on the feature's own pool.
pub struct PostgresTombstones {
    pool: PgPool,
}

impl PostgresTombstones {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl Tombstones for PostgresTombstones {
    async fn lay(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), TombstonesError> {
        sqlx::query(LAY)
            .bind(kind)
            .bind(id)
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(TombstonesError::backend)?)
            .await
            .map_err(TombstonesError::backend)?;

        Ok(())
    }

    async fn lay_again(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), TombstonesError> {
        sqlx::query(LAY_AGAIN)
            .bind(kind)
            .bind(id)
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(TombstonesError::backend)?)
            .await
            .map_err(TombstonesError::backend)?;

        Ok(())
    }

    async fn laid_among(
        &self,
        within: Option<&mut Transaction>,
        kind: &str,
        ids: &[&str],
    ) -> Result<HashSet<String>, TombstonesError> {
        Ok(sqlx::query_scalar::<_, String>(LAID_AMONG)
            .bind(kind)
            .bind(ids)
            .fetch_all(postgres::reader(within, &self.pool).map_err(TombstonesError::backend)?)
            .await
            .map_err(TombstonesError::backend)?
            .into_iter()
            .collect())
    }

    async fn laid_at(
        &self,
        within: Option<&mut Transaction>,
        kind: &str,
        id: &str,
    ) -> Result<Option<OffsetDateTime>, TombstonesError> {
        sqlx::query_scalar::<_, i64>(LAID_AT)
            .bind(kind)
            .bind(id)
            .fetch_optional(postgres::reader(within, &self.pool).map_err(TombstonesError::backend)?)
            .await
            .map_err(TombstonesError::backend)?
            .map(crate::from_microseconds)
            .transpose()
    }

    async fn forget_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, TombstonesError> {
        Ok(sqlx::query(FORGET_LAID_BEFORE)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(postgres::connection(transaction).map_err(TombstonesError::backend)?)
            .await
            .map_err(TombstonesError::backend)?
            .rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;
    use transactions::{PostgresTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct OnPostgres {
        fixture: PostgresFixture,
        store: PostgresTombstones,
        transactions: PostgresTransactions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Store = PostgresTombstones;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool: PgPool = fixture.create_schema("tombstones").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                store: PostgresTombstones::new(pool.clone()),
                transactions: PostgresTransactions::new(pool),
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

    crate::conformance_tests!(OnPostgres);
}
