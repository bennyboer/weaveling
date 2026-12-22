use async_trait::async_trait;
use test_harness::SqliteFixture;
use transacting::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::{SqliteBlockCatalog, SqliteKnownAccounts};
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    catalog: SqliteBlockCatalog,
    accounts: SqliteKnownAccounts,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Catalog = SqliteBlockCatalog;
    type Accounts = SqliteKnownAccounts;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("blocks").await;
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            catalog: SqliteBlockCatalog::new(pool.clone()),
            accounts: SqliteKnownAccounts::new(pool),
        }
    }

    fn catalog(&self) -> &Self::Catalog {
        &self.catalog
    }

    fn accounts(&self) -> &Self::Accounts {
        &self.accounts
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

crate::conformance_tests!(OnSqlite);
