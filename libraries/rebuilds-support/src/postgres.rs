use async_trait::async_trait;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use transactions::Transaction;
use transactions::postgres;

use crate::{RebuildRuns, Run, RunsError};

const RUN_OF: &str = "SELECT run FROM rebuilds WHERE list = $1";

const KEEP: &str = "
    INSERT INTO rebuilds (list, run) VALUES ($1, $2)
    ON CONFLICT (list) DO UPDATE SET run = excluded.run
";

const LEDGER: &str = "_sqlx_migrations_rebuilds";

/// The table of the rebuilds, with a ledger of its own beside the feature's.
pub fn migrations() -> Migrator {
    let mut rebuilding = sqlx::migrate!("./migrations/postgres");
    rebuilding.dangerous_set_table_name(LEDGER);

    rebuilding
}

/// The rebuilds of a feature's lists, kept on PostgreSQL in the feature's own database.
pub struct PostgresRebuildRuns {
    pool: PgPool,
}

impl PostgresRebuildRuns {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RebuildRuns for PostgresRebuildRuns {
    async fn run_of(&self, list: &str) -> Result<Option<Run>, RunsError> {
        sqlx::query_scalar::<_, serde_json::Value>(RUN_OF)
            .bind(list)
            .fetch_optional(&self.pool)
            .await
            .map_err(RunsError::backend)?
            .map(|run| serde_json::from_value(run).map_err(RunsError::backend))
            .transpose()
    }

    async fn keep(&self, transaction: &mut Transaction, run: &Run) -> Result<(), RunsError> {
        sqlx::query(KEEP)
            .bind(&run.rebuild.list)
            .bind(serde_json::to_value(run).map_err(RunsError::backend)?)
            .execute(postgres::connection(transaction).map_err(RunsError::backend)?)
            .await
            .map_err(RunsError::backend)?;

        Ok(())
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
        store: PostgresRebuildRuns,
        transactions: PostgresTransactions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Store = PostgresRebuildRuns;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool: PgPool = fixture.create_schema("rebuilds").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                store: PostgresRebuildRuns::new(pool.clone()),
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
