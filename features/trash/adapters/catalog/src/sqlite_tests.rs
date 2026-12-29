use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteTrashList;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    list: SqliteTrashList,
    tombstones: SqliteTombstones,
}

#[async_trait]
impl Workbench for OnSqlite {
    type List = SqliteTrashList;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool: SqlitePool = fixture.create_database("trash").await;
        for migrations in [sqlite::migrations(), tombstones::sqlite::migrations()] {
            migrations
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");
        }

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            list: SqliteTrashList::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool),
        }
    }

    fn list(&self) -> &Self::List {
        &self.list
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
