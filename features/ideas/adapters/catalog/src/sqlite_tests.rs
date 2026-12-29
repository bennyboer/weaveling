use async_trait::async_trait;
use ideas_core::{IdeaCatalog, IdeaId, ProjectLink};
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteIdeaCatalog;
use crate::suite;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    pool: SqlitePool,
    transactions: SqliteTransactions,
    store: SqliteIdeaCatalog,
    tombstones: SqliteTombstones,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Store = SqliteIdeaCatalog;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool: SqlitePool = fixture.create_database("ideas").await;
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
            store: SqliteIdeaCatalog::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool.clone()),
            pool,
        }
    }

    fn store(&self) -> &Self::Store {
        &self.store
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

crate::conformance_tests!(OnSqlite);

#[tokio::test]
async fn a_version_below_zero_is_refused_rather_than_read_as_a_huge_one() {
    // given: a remembered idea
    let bench = OnSqlite::setup().await;
    bench
        .committing()
        .remember(&suite::a_summary(
            IdeaId::generate(clock::at(1_000)),
            "project_1",
            "The Loom",
        ))
        .await
        .expect("remembering should succeed");
    // and: its stored version set below zero
    sqlx::query("UPDATE idea_summaries SET version = -3")
        .execute(&bench.pool)
        .await
        .expect("editing the file by hand should succeed");

    // when: its project is listed
    let found = bench
        .store
        .in_project(&ProjectLink::from("project_1"))
        .await;

    // then: the listing is refused
    assert!(found.is_err(), "{found:?}");

    bench.cleanup().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn remembering_and_forgetting_at_once_never_leaves_a_forgotten_idea_standing() {
    // given: a catalog
    let bench = OnSqlite::setup().await;
    let catalog = bench.committing();

    // when: ideas are remembered and forgotten at once
    for nth in 0..40 {
        let summary = suite::a_summary(
            IdeaId::generate(clock::at(1_000 + nth)),
            "project_1",
            "The Loom",
        );
        let (remembered, forgotten) = tokio::join!(
            catalog.remember(&summary),
            catalog.forget(&summary.id, clock::at(5_000)),
        );
        remembered.expect("remembering should succeed");
        forgotten.expect("forgetting should succeed");
    }

    // then: none of them stands
    assert!(
        catalog
            .in_project(&ProjectLink::from("project_1"))
            .await
            .expect("listing should succeed")
            .is_empty(),
        "a remember racing a forget must never bring the forgotten idea back"
    );
    bench.cleanup().await;
}
