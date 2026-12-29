use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;

use transactions::{SqliteTransactions, Transactions};

use crate::Registry;
use crate::sqlite;
use crate::sqlite::SqliteRegistry;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    pool: SqlitePool,
    store: SqliteRegistry,
    transactions: SqliteTransactions,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Store = SqliteRegistry;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool: SqlitePool = fixture.create_database("registry").await;
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            store: SqliteRegistry::new(pool.clone()),
            transactions: SqliteTransactions::new(pool.clone()),
            pool,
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

#[tokio::test]
async fn a_race_for_one_key_leaves_exactly_one_winner() {
    // given: a registry
    let bench = OnSqlite::setup().await;
    let registry = std::sync::Arc::new(SqliteRegistry::new(bench.pool.clone()));

    // when: eight claim one key at once
    let racing: Vec<_> = (1..=8)
        .map(|nth| {
            let registry = registry.clone();
            let transactions = SqliteTransactions::new(bench.pool.clone());

            tokio::spawn(async move {
                let mut transaction = transactions
                    .begin()
                    .await
                    .expect("beginning should succeed");
                let held = registry
                    .claim(
                        &mut transaction,
                        "board",
                        "project_1",
                        &format!("board_{nth}"),
                    )
                    .await
                    .expect("claiming should succeed");
                transaction
                    .finish()
                    .await
                    .expect("finishing should succeed");

                held
            })
        })
        .collect();

    let mut held = Vec::new();
    for attempt in racing {
        held.push(attempt.await.expect("the claim should not panic"));
    }

    // then: all are told the same holder
    let first = held.first().expect("eight claims were made").clone();
    assert!(
        held.iter().all(|held| held == &first),
        "eight concurrent opens must all be told the same board, got {held:?}"
    );

    bench.cleanup().await;
}
