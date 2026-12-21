use async_trait::async_trait;
use test_harness::PostgresFixture;

use crate::deliveries::postgres;
use crate::deliveries::postgres::PostgresDeliveries;
use crate::deliveries::suite;
use crate::deliveries::suite::Workbench;
use crate::delivering::Deliveries;
use crate::message::Message;
use crate::routing::RoutingKey;

struct OnPostgres {
    fixture: PostgresFixture,
    store: PostgresDeliveries,
}

#[async_trait]
impl Workbench for OnPostgres {
    type Store = PostgresDeliveries;

    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("messaging").await;
        postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty namespace");

        Self {
            fixture,
            store: PostgresDeliveries::new(pool),
        }
    }

    fn store(&self) -> &Self::Store {
        &self.store
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

crate::conformance_tests!(OnPostgres);

#[tokio::test]
async fn a_batch_refused_part_way_keeps_none_of_it() {
    // given: a message and one whose payload PostgreSQL refuses to keep
    let bench = OnPostgres::setup().await;
    let kept = suite::a_message("idea.captured");
    let refused = Message::opening(
        RoutingKey::parse("idea.retitled").expect("a plain key is fine"),
        serde_json::json!({ "title": "nul\u{0}" }),
        clock::at(1_000),
    );

    // when: both are enqueued as one batch
    let enqueued = bench
        .store()
        .enqueue_all(&[
            (suite::a_listener("catalogue-idea"), kept),
            (suite::a_listener("catalogue-idea"), refused),
        ])
        .await;

    // then: the batch is refused
    assert!(enqueued.is_err(), "a NUL cannot be kept in jsonb");
    // and: none of it waits, so the relay can hand the whole batch over again
    assert_eq!(
        bench.store().waiting().await.expect("counting"),
        0,
        "a batch kept in part would be handed over again in whole, and its first part twice"
    );
    bench.cleanup().await;
}
