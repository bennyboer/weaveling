use async_trait::async_trait;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::{SqliteBlockCatalog, SqliteKnownAccounts};
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    catalog: SqliteBlockCatalog,
    accounts: SqliteKnownAccounts,
    tombstones: SqliteTombstones,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Catalog = SqliteBlockCatalog;
    type Accounts = SqliteKnownAccounts;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("blocks").await;
        for migrations in [sqlite::migrations(), tombstones::sqlite::migrations()] {
            migrations
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");
        }

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            catalog: SqliteBlockCatalog::new(pool.clone()),
            accounts: SqliteKnownAccounts::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool),
        }
    }

    fn catalog(&self) -> &Self::Catalog {
        &self.catalog
    }

    fn accounts(&self) -> &Self::Accounts {
        &self.accounts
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
