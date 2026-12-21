#![cfg(feature = "postgres")]

mod journeys;
mod mail_drop;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use test_harness::PostgresFixture;
use weaveling_service_api::{Storage, Unprepared};
use wiring::Databases;

use journeys::{Backend, DATABASES, Journey};

struct OnPostgres {
    fixture: PostgresFixture,
    schemas: SchemaEach,
}

#[derive(Clone)]
struct SchemaEach {
    pools: Arc<HashMap<&'static str, PgPool>>,
}

impl SchemaEach {
    fn of(&self, database: &str) -> &PgPool {
        self.pools
            .get(database)
            .unwrap_or_else(|| panic!("the fixture should have made a {database} schema"))
    }
}

#[async_trait]
impl Databases for SchemaEach {
    async fn ready(&self, feature: &str) -> Result<PgPool, Unprepared> {
        self.pools
            .get(feature)
            .cloned()
            .ok_or_else(|| Unprepared::Unreachable {
                database: feature.to_owned(),
                why: "the fixture made no schema for it".to_owned(),
            })
    }

    fn connections_each(&self) -> u32 {
        self.pools
            .values()
            .map(|pool| pool.options().get_max_connections())
            .min()
            .unwrap_or(1)
    }
}

#[async_trait]
impl Backend for OnPostgres {
    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let mut pools = HashMap::new();
        for database in DATABASES {
            pools.insert(database, fixture.create_schema(database).await);
        }

        Self {
            fixture,
            schemas: SchemaEach {
                pools: Arc::new(pools),
            },
        }
    }

    fn storage(&self) -> Storage {
        Storage::Postgres(Arc::new(self.schemas.clone()))
    }

    async fn read(&self, database: &str, query: &'static str) -> Vec<String> {
        transacting::postgres::retried(|| {
            sqlx::query_scalar(query).fetch_all(self.schemas.of(database))
        })
        .await
        .expect("reading should succeed, a race lost to the server being tried again")
    }

    async fn count(&self, database: &str, query: &'static str) -> i64 {
        transacting::postgres::retried(|| {
            sqlx::query_scalar(query).fetch_one(self.schemas.of(database))
        })
        .await
        .expect("counting should succeed, a race lost to the server being tried again")
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

journeys!(OnPostgres);

#[tokio::test(flavor = "multi_thread")]
async fn a_server_keeps_an_address_signed_up_in_the_accounts_database() {
    // given: a server with accounts
    let journey = Journey::<OnPostgres>::with_accounts().await;

    // when: an address signs up
    journey
        .server
        .post("/api/accounts")
        .json(&json!({ "email": "ada@example.com", "name": "Ada", "password": "correct horse battery" }))
        .await
        .assert_status(StatusCode::ACCEPTED);

    // then: the accounts database keeps it and the one event
    assert_eq!(
        journey
            .backend
            .read("accounts", "SELECT email FROM account_email_addresses")
            .await,
        vec!["ada@example.com".to_owned()]
    );
    assert_eq!(
        journey
            .backend
            .count("accounts", "SELECT count(*) FROM events")
            .await,
        1
    );
    journey.end().await;
}
