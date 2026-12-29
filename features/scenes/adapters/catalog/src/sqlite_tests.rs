use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::{SqliteQuotationRestylingTasks, SqliteSceneCatalog};
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    catalog: SqliteSceneCatalog,
    tombstones: SqliteTombstones,
    tasks: SqliteQuotationRestylingTasks,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Catalog = SqliteSceneCatalog;
    type Tasks = SqliteQuotationRestylingTasks;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool: SqlitePool = fixture.create_database("scenes").await;
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");
        tombstones::sqlite::migrations()
            .run(&pool)
            .await
            .expect("the tombstones should lay down beside the catalog");

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            catalog: SqliteSceneCatalog::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool.clone()),
            tasks: SqliteQuotationRestylingTasks::new(pool),
        }
    }

    fn catalog(&self) -> &Self::Catalog {
        &self.catalog
    }

    fn tasks(&self) -> &Self::Tasks {
        &self.tasks
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    fn tombstones(&self) -> &dyn Tombstones {
        &self.tombstones
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

crate::suite::conformance_tests!(OnSqlite);
