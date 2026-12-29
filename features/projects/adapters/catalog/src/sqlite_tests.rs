use async_trait::async_trait;
use projects_core::{ProjectCatalog, ProjectId};
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteProjectCatalog;
use crate::suite;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    pool: SqlitePool,
    transactions: SqliteTransactions,
    store: SqliteProjectCatalog,
    tombstones: SqliteTombstones,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Store = SqliteProjectCatalog;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("projects").await;
        tombstones::sqlite::migrations()
            .run(&pool)
            .await
            .expect("the tombstones should lay down beside the catalog");
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            store: SqliteProjectCatalog::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool.clone()),
            pool,
        }
    }

    fn store(&self) -> &Self::Store {
        &self.store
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

#[tokio::test]
async fn a_version_below_zero_is_refused_rather_than_read_as_a_huge_one() {
    // given: a remembered project
    let bench = OnSqlite::setup().await;
    bench
        .committing()
        .remember(&suite::a_summary(
            ProjectId::generate(clock::at(1_000)),
            "The Silent Loom",
        ))
        .await
        .expect("remembering should succeed");
    // and: its version set below zero by hand
    sqlx::query("UPDATE project_summaries SET version = -3")
        .execute(&bench.pool)
        .await
        .expect("editing the file by hand should succeed");

    // when: the catalog is listed
    let found = bench.store.all().await;

    // then: the listing is refused
    assert!(found.is_err(), "{found:?}");

    bench.cleanup().await;
}

#[tokio::test]
async fn a_time_nothing_can_read_is_refused_rather_than_guessed() {
    // given: a remembered project
    let bench = OnSqlite::setup().await;
    bench
        .committing()
        .remember(&suite::a_summary(
            ProjectId::generate(clock::at(1_000)),
            "The Silent Loom",
        ))
        .await
        .expect("remembering should succeed");
    // and: a moment set by hand that no one can read
    sqlx::query("UPDATE project_summaries SET updated_at = 9223372036854775807")
        .execute(&bench.pool)
        .await
        .expect("editing the file by hand should succeed");

    // when: the catalog is listed
    let found = bench.store.all().await;

    // then: the listing is refused
    assert!(found.is_err(), "{found:?}");

    bench.cleanup().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn remembering_and_forgetting_at_once_never_leaves_a_forgotten_project_standing() {
    // given: a catalog
    let bench = OnSqlite::setup().await;
    let catalog = bench.committing();

    // when: each of many projects is remembered and forgotten at once
    for nth in 0..40 {
        let summary =
            suite::a_summary(ProjectId::generate(clock::at(1_000 + nth)), "Working Title");
        let (remembered, forgotten) = tokio::join!(
            catalog.remember(&summary),
            catalog.forget(&summary.id, clock::at(5_000)),
        );
        remembered.expect("remembering should succeed");
        forgotten.expect("forgetting should succeed");
    }

    // then: nothing is listed
    assert!(
        catalog
            .all()
            .await
            .expect("listing should succeed")
            .is_empty(),
        "a remember racing a forget must never bring the forgotten project back"
    );
    bench.cleanup().await;
}
