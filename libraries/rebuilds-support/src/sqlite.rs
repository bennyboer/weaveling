use async_trait::async_trait;
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use transactions::Transaction;
use transactions::sqlite;

use crate::{RebuildRuns, Run, RunsError};

const RUN_OF: &str = "SELECT run FROM rebuilds WHERE list = ?1";

const KEEP_FIRST: &str = "
    INSERT INTO rebuilds (list, changes, run) VALUES (?1, ?2, ?3)
    ON CONFLICT (list) DO NOTHING
";

const KEEP_IN_PLACE: &str = "
    UPDATE rebuilds SET changes = ?3, run = ?4
    WHERE list = ?2 AND changes = ?1
";

const LEDGER: &str = "_sqlx_migrations_rebuilds";

/// The table of the rebuilds, with a ledger of its own beside the feature's.
pub fn migrations() -> Migrator {
    let mut rebuilding = sqlx::migrate!("./migrations/sqlite");
    rebuilding.dangerous_set_table_name(LEDGER);

    rebuilding
}

/// The rebuilds of a feature's lists, kept on SQLite in the feature's own database.
pub struct SqliteRebuildRuns {
    pool: SqlitePool,
}

impl SqliteRebuildRuns {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RebuildRuns for SqliteRebuildRuns {
    async fn run_of(&self, list: &str) -> Result<Option<Run>, RunsError> {
        sqlx::query_scalar::<_, String>(RUN_OF)
            .bind(list)
            .fetch_optional(&self.pool)
            .await
            .map_err(RunsError::backend)?
            .map(|run| serde_json::from_str(&run).map_err(RunsError::backend))
            .transpose()
    }

    async fn keep(
        &self,
        transaction: &mut Transaction,
        run: &Run,
        kept_at: Option<u64>,
    ) -> Result<bool, RunsError> {
        let written = serde_json::to_string(run).map_err(RunsError::backend)?;
        let keeping = match kept_at {
            None => sqlx::query(KEEP_FIRST),
            Some(kept_at) => sqlx::query(KEEP_IN_PLACE).bind(crate::changes_column(kept_at)),
        };
        let kept = keeping
            .bind(&run.rebuild.list)
            .bind(crate::changes_column(run.rebuild.changes))
            .bind(written)
            .execute(sqlite::connection(transaction).map_err(RunsError::backend)?)
            .await
            .map_err(RunsError::backend)?
            .rows_affected();

        Ok(kept == 1)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::SqliteFixture;
    use transactions::{SqliteTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct OnSqlite {
        fixture: SqliteFixture,
        store: SqliteRebuildRuns,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteRebuildRuns;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("rebuilds").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                store: SqliteRebuildRuns::new(pool.clone()),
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

    crate::conformance_tests!(OnSqlite);
}
