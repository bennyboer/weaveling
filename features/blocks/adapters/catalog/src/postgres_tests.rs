use async_trait::async_trait;
use test_harness::PostgresFixture;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::{PostgresTransactions, Transactions};

use crate::postgres;
use crate::postgres::{PostgresBlockCatalog, PostgresKnownAccounts};
use crate::suite::Workbench;

struct OnPostgres {
    fixture: PostgresFixture,
    transactions: PostgresTransactions,
    catalog: PostgresBlockCatalog,
    accounts: PostgresKnownAccounts,
    tombstones: PostgresTombstones,
}

#[async_trait]
impl Workbench for OnPostgres {
    type Catalog = PostgresBlockCatalog;
    type Accounts = PostgresKnownAccounts;

    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("blocks").await;
        for migrations in [postgres::migrations(), tombstones::postgres::migrations()] {
            migrations
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");
        }

        Self {
            fixture,
            transactions: PostgresTransactions::new(pool.clone()),
            catalog: PostgresBlockCatalog::new(pool.clone()),
            accounts: PostgresKnownAccounts::new(pool.clone()),
            tombstones: PostgresTombstones::new(pool),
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

crate::conformance_tests!(OnPostgres);
