use accounts_core::{EmailAddress, InvitationScope, InvitationTicket, TokenDigest};
use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteSecrets;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    pool: SqlitePool,
    store: SqliteSecrets,
    transactions: SqliteTransactions,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Store = SqliteSecrets;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("accounts").await;
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            pool: pool.clone(),
            store: SqliteSecrets::new(pool.clone()),
            transactions: SqliteTransactions::new(pool),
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
async fn a_retired_ticket_keeps_no_address_digest_project_nor_time() {
    // given: a ticket into a project
    let bench = OnSqlite::setup().await;
    let committing = bench.committing();
    committing
        .keep_ticket(
            &TokenDigest::kept("ab12".to_owned()),
            &InvitationTicket {
                invitation: "invitation_ada".to_owned(),
                to: EmailAddress::new("ada@example.com").expect("a plain address"),
                until: clock::at(5_000),
                scope: InvitationScope::Project {
                    project: "project_loom".to_owned(),
                },
                by_an_operator: true,
            },
        )
        .await
        .expect("keeping should succeed");

    // when: its invitation is retired
    committing
        .retire_ticket("invitation_ada", 1_000)
        .await
        .expect("retiring should succeed");

    // then: its row keeps nothing but the tombstone
    let (digest, email, project, by_an_operator): (Option<String>, Option<String>, Option<String>, bool) =
        sqlx::query_as(
            "SELECT digest, email, project, by_an_operator FROM account_invitation_tickets WHERE invitation = ?1",
        )
        .bind("invitation_ada")
        .fetch_one(&bench.pool)
        .await
        .expect("the tombstone is kept");
    assert_eq!(
        (digest, email, project, by_an_operator),
        (None, None, None, false)
    );
    let until_kept: bool = sqlx::query_scalar(
        "SELECT until IS NOT NULL FROM account_invitation_tickets WHERE invitation = ?1",
    )
    .bind("invitation_ada")
    .fetch_one(&bench.pool)
    .await
    .expect("the tombstone is kept");
    assert!(!until_kept, "the time it held until is erased too");
    bench.cleanup().await;
}
