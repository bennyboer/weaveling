use async_trait::async_trait;
use notifications_core::KnownProjects;
use projects_support::SqliteKnownProjects;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::SqliteNoticeCatalog;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    store: SqliteNoticeCatalog,
    projects: SqliteKnownProjects,
    tombstones: SqliteTombstones,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Store = SqliteNoticeCatalog;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("notifications").await;
        for laying in [
            sqlite::migrations(),
            projects_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
        ] {
            laying
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");
        }

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            store: SqliteNoticeCatalog::new(pool.clone()),
            projects: SqliteKnownProjects::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool),
        }
    }

    fn store(&self) -> &Self::Store {
        &self.store
    }

    fn projects(&self) -> &dyn KnownProjects {
        &self.projects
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
