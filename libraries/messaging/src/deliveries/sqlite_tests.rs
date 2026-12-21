use std::time::Duration;

use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;

use crate::deliveries::sqlite;
use crate::deliveries::sqlite::SqliteDeliveries;
use crate::deliveries::suite;
use crate::deliveries::suite::Workbench;
use crate::delivering::Deliveries;

struct OnSqlite {
    fixture: SqliteFixture,
    pool: SqlitePool,
    store: SqliteDeliveries,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Store = SqliteDeliveries;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("messaging").await;
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            store: SqliteDeliveries::new(pool.clone()),
            pool,
        }
    }

    fn store(&self) -> &Self::Store {
        &self.store
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

crate::conformance_tests!(OnSqlite);

#[tokio::test]
async fn an_enqueued_delivery_wakes_whoever_is_waiting_for_one() {
    // given: someone waiting for deliveries on sqlite
    let bench = OnSqlite::setup().await;
    let mut wakes = bench
        .store()
        .wakes()
        .await
        .expect("asking for wake-ups is not a failure");

    // when: a delivery is enqueued
    bench
        .store()
        .enqueue(
            &suite::a_listener("catalogue-idea"),
            &suite::a_message("idea.captured"),
        )
        .await
        .expect("enqueuing should succeed");
    // then: they are woken
    let woken = tokio::time::timeout(Duration::from_secs(1), wakes.woken()).await;

    assert!(
        woken.is_ok(),
        "enqueue does its own write, so unlike the outbox it can wake the consumer the moment it lands"
    );

    bench.cleanup().await;
}

#[tokio::test]
async fn the_schema_keeps_its_own_ledger_and_the_index_claiming_relies_on() {
    // given: deliveries laid down on sqlite
    let bench = OnSqlite::setup().await;

    // when: the tables and indexes of its file are listed
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(&bench.pool)
    .await
    .expect("reading the catalog should succeed");
    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND sql IS NOT NULL ORDER BY name",
    )
    .fetch_all(&bench.pool)
    .await
    .expect("reading the catalog should succeed");

    // then: they are its own ledger and the index claiming relies on
    assert_eq!(tables, vec!["_sqlx_migrations_deliveries", "deliveries"]);
    assert_eq!(indexes, vec!["deliveries_due"]);

    bench.cleanup().await;
}
