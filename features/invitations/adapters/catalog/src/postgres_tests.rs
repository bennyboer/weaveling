use std::sync::Arc;

use async_trait::async_trait;
use invitations_core::{CatalogError, InvitationCatalog, InvitationId, TokenKeys};
use sqlx::PgPool;
use test_harness::PostgresFixture;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::{PostgresTransactions, Transactions, Tried};

use crate::invitations_postgres::PostgresInvitationCatalog;
use crate::invitations_suite;
use crate::invitations_suite::Workbench;
use crate::keys_postgres::PostgresTokenKeys;
use crate::postgres;

struct OnPostgres {
    fixture: PostgresFixture,
    pool: PgPool,
    transactions: PostgresTransactions,
    store: PostgresInvitationCatalog,
    tombstones: PostgresTombstones,
}

#[async_trait]
impl Workbench for OnPostgres {
    type Store = PostgresInvitationCatalog;

    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool: PgPool = fixture.create_schema("invitations").await;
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
            store: PostgresInvitationCatalog::new(pool.clone()),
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
    // given: the list on postgres
    let bench = OnPostgres::setup().await;

    // when: the collation of its id column is read
    let collation: Option<String> = sqlx::query_scalar(
        "SELECT collation_name::text
         FROM information_schema.columns
         WHERE table_schema = $1 AND table_name = 'invitation_summaries' AND column_name = 'invitation'",
    )
    .bind(bench.fixture.schema_of("invitations"))
    .fetch_one(&bench.pool)
    .await
    .expect("reading the list should succeed");

    // then: it sorts bytewise
    assert_eq!(
        collation.as_deref(),
        Some("C"),
        "the id orders the listing and pages it, so it must sort bytewise"
    );

    bench.cleanup().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn remembering_and_forgetting_at_once_never_leaves_a_forgotten_invitation_standing() {
    // given: the list on postgres
    let bench = OnPostgres::setup().await;
    let catalog = Arc::new(PostgresInvitationCatalog::new(bench.pool.clone()));
    let transactions = Arc::new(PostgresTransactions::new(bench.pool.clone()));

    // when: invitations are remembered and forgotten at once, again and again
    for nth in 0..40 {
        let summary = invitations_suite::a_summary(
            InvitationId::generate(clock::at(1_000 + nth)),
            "ada@example.com",
        );
        let (remembering, forgetting) = (catalog.clone(), catalog.clone());
        let (remembered_in, forgotten_in) = (transactions.clone(), transactions.clone());
        let id = summary.id;
        let (remembered, forgotten) = tokio::join!(
            tokio::spawn(async move {
                transactions::retrying!(&*remembered_in, |transaction| {
                    remembering
                        .remember(transaction, &summary)
                        .await
                        .map_err(Tried::Refused)?;
                    Ok::<_, Tried<CatalogError>>(())
                })
            }),
            tokio::spawn(async move {
                transactions::retrying!(&*forgotten_in, |transaction| {
                    forgetting
                        .forget(transaction, &id, clock::at(5_000))
                        .await
                        .map_err(Tried::Refused)?;
                    Ok::<_, Tried<CatalogError>>(())
                })
            }),
        );
        remembered
            .expect("remembering should not panic")
            .expect("remembering should succeed");
        forgotten
            .expect("forgetting should not panic")
            .expect("forgetting should succeed");
    }

    // then: none of them stands
    assert!(
        catalog
            .listed_after(None, 100)
            .await
            .expect("listing should succeed")
            .is_empty(),
        "a remember racing a forget must never bring the forgotten invitation back"
    );
    bench.cleanup().await;
}

#[tokio::test]
async fn the_token_key_is_drawn_once_and_kept_however_many_ask_at_once() {
    // given: the token keys on postgres
    let bench = OnPostgres::setup().await;
    let keys = Arc::new(PostgresTokenKeys::new(bench.pool.clone()));

    // when: many ask for the key at once
    let asked: Vec<_> = futures_util::future::join_all((0..8).map(|_| {
        let keys = keys.clone();
        async move { keys.key().await.expect("a key is at hand") }
    }))
    .await;

    // then: all are told the one key
    assert!(
        asked.iter().all(|key| *key == asked[0]),
        "every invitation issued and mailed is derived under the one key"
    );
    // and: a restart finds it
    assert_eq!(
        PostgresTokenKeys::new(bench.pool.clone())
            .key()
            .await
            .expect("a key is at hand"),
        asked[0],
        "a restart finds the key it drew"
    );

    bench.cleanup().await;
}
