use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteAppearanceCatalog;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    catalog: SqliteAppearanceCatalog,
    tombstones: SqliteTombstones,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Catalog = SqliteAppearanceCatalog;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool: SqlitePool = fixture.create_database("appearances").await;
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");
        tombstones::sqlite::migrations()
            .run(&pool)
            .await
            .expect("the tombstones should lay down beside the catalog");
        trash_support::sqlite::migrations()
            .run(&pool)
            .await
            .expect("what lies in the trash should lay down beside the catalog");

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool.clone()),
            catalog: SqliteAppearanceCatalog::new(pool),
        }
    }

    fn catalog(&self) -> &Self::Catalog {
        &self.catalog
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
