use std::sync::Arc;

use async_trait::async_trait;
use notifications_core::AddressKeys;
use test_harness::SqliteFixture;
use transacting::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteNoticeCatalog;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    store: SqliteNoticeCatalog,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Store = SqliteNoticeCatalog;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("notifications").await;
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            store: SqliteNoticeCatalog::new(pool),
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
async fn the_address_key_is_drawn_once_and_kept_however_many_ask_at_once() {
    // given: the address keys on sqlite
    let fixture = SqliteFixture::setup();
    let pool = fixture.create_database("notifications").await;
    sqlite::migrations()
        .run(&pool)
        .await
        .expect("the schema should lay down");
    let keys = Arc::new(sqlite::SqliteAddressKeys::new(pool.clone()));

    // when: many ask for the key at once
    let asked: Vec<_> = futures_util::future::join_all((0..8).map(|_| {
        let keys = keys.clone();
        async move { keys.key().await.expect("a key is at hand") }
    }))
    .await;

    // then: all are told the one key
    assert!(
        asked.iter().all(|key| *key == asked[0]),
        "every address's digest and every unsubscribe token are made with the one key"
    );
    // and: a restart finds it
    assert_eq!(
        sqlite::SqliteAddressKeys::new(pool.clone())
            .key()
            .await
            .expect("a key is at hand"),
        asked[0],
        "a restart must find the key, or unsubscribed addresses would get mail again"
    );

    fixture.cleanup().await;
}
