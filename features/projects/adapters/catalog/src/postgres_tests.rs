use async_trait::async_trait;
use projects_core::{ProjectCatalog, ProjectId};
use sqlx::PgPool;
use test_harness::PostgresFixture;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::{PostgresTransactions, Transactions};

use crate::postgres;
use crate::postgres::PostgresProjectCatalog;
use crate::suite;
use crate::suite::Workbench;

struct OnPostgres {
    fixture: PostgresFixture,
    pool: PgPool,
    transactions: PostgresTransactions,
    store: PostgresProjectCatalog,
    tombstones: PostgresTombstones,
}

#[async_trait]
impl Workbench for OnPostgres {
    type Store = PostgresProjectCatalog;

    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool: PgPool = fixture.create_schema("projects").await;
        tombstones::postgres::migrations()
            .run(&pool)
            .await
            .expect("the tombstones should lay down beside the catalog");
        postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty namespace");

        Self {
            fixture,
            transactions: PostgresTransactions::new(pool.clone()),
            store: PostgresProjectCatalog::new(pool.clone()),
            tombstones: PostgresTombstones::new(pool.clone()),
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

crate::conformance_tests!(OnPostgres);

#[tokio::test]
async fn the_id_column_sorts_bytewise_whatever_the_database_locale_is() {
    // given: a catalog
    let bench = OnPostgres::setup().await;

    // when: the collation of its id column is read
    let collation: Option<String> = sqlx::query_scalar(
        "SELECT collation_name::text
         FROM information_schema.columns
         WHERE table_schema = $1 AND table_name = 'project_summaries' AND column_name = 'project'",
    )
    .bind(bench.fixture.schema_of("projects"))
    .fetch_one(&bench.pool)
    .await
    .expect("reading the catalog should succeed");

    // then: it sorts bytewise
    assert_eq!(
        collation.as_deref(),
        Some("C"),
        "the id orders the listing, so it must sort bytewise — base62 ids only sort by age \
         under the C collation, and a glibc locale puts 'a' before 'A'"
    );

    bench.cleanup().await;
}

#[tokio::test]
async fn a_version_below_zero_is_refused_rather_than_read_as_a_huge_one() {
    // given: a remembered project
    let bench = OnPostgres::setup().await;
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
        .expect("editing the table by hand should succeed");

    // when: the catalog is listed
    let found = bench.store.all().await;

    // then: the listing is refused
    assert!(found.is_err(), "{found:?}");

    bench.cleanup().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn remembering_and_forgetting_at_once_never_leaves_a_forgotten_project_standing() {
    // given: a catalog
    let bench = OnPostgres::setup().await;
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
