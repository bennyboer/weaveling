use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteWordCountCatalog;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    catalog: SqliteWordCountCatalog,
    tombstones: SqliteTombstones,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Catalog = SqliteWordCountCatalog;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool: SqlitePool = fixture.create_database("statistics").await;
        for migrations in [
            sqlite::migrations(),
            tombstones::sqlite::migrations(),
            trash_support::sqlite::migrations(),
        ] {
            migrations
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");
        }

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            catalog: SqliteWordCountCatalog::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool),
        }
    }

    fn catalog(&self) -> &Self::Catalog {
        &self.catalog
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

crate::suite::conformance_tests!(OnSqlite);
