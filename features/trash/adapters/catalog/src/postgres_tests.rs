use async_trait::async_trait;
use sqlx::PgPool;
use test_harness::PostgresFixture;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::{PostgresTransactions, Transactions};

use crate::postgres;
use crate::postgres::PostgresTrashList;
use crate::suite::Workbench;

struct OnPostgres {
    fixture: PostgresFixture,
    transactions: PostgresTransactions,
    list: PostgresTrashList,
    tombstones: PostgresTombstones,
}

#[async_trait]
impl Workbench for OnPostgres {
    type List = PostgresTrashList;

    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool: PgPool = fixture.create_schema("trash").await;
        for migrations in [postgres::migrations(), tombstones::postgres::migrations()] {
            migrations
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");
        }

        Self {
            fixture,
            transactions: PostgresTransactions::new(pool.clone()),
            list: PostgresTrashList::new(pool.clone()),
            tombstones: PostgresTombstones::new(pool),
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

crate::suite::conformance_tests!(OnPostgres);
