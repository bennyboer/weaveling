use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::workbench::Workbench;

/// The feature's database, laid out afresh, with a catalog over it.
struct OnSqlite<C> {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    tombstones: SqliteTombstones,
    catalog: C,
}

impl<C> OnSqlite<C> {
    async fn over(catalog: fn(SqlitePool) -> C) -> Self {
        let fixture = SqliteFixture::setup();
        let pool: SqlitePool = fixture.create_database("comments").await;
        tombstones::sqlite::migrations()
            .run(&pool)
            .await
            .expect("the tombstones should lay down beside");
        readings_support::sqlite::migrations()
            .run(&pool)
            .await
            .expect("the reading copies should lay down beside");
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool.clone()),
            catalog: catalog(pool),
        }
    }
}

macro_rules! on_sqlite {
    ($module:ident, $catalog:ty, $suite:path) => {
        mod $module {
            use super::*;

            #[async_trait]
            impl Workbench for OnSqlite<$catalog> {
                type Catalog = $catalog;

                async fn setup() -> Self {
                    OnSqlite::over(<$catalog>::new).await
                }

                fn catalog(&self) -> &Self::Catalog {
                    &self.catalog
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

            $suite!(OnSqlite<$catalog>);
        }
    };
}

on_sqlite!(
    comments,
    crate::SqliteCommentCatalog,
    crate::comments_suite::comments_conformance_tests
);
on_sqlite!(
    drafts_dropped,
    crate::drafts_dropped_sqlite::SqliteBeside,
    crate::drafts_dropped_suite::drafts_dropped_conformance_tests
);
on_sqlite!(
    guest_names,
    crate::SqliteKnownGuests,
    crate::guest_names_suite::guest_names_conformance_tests
);
on_sqlite!(
    outlines,
    crate::SqliteKnownOutlines,
    crate::outlines_suite::outlines_conformance_tests
);
on_sqlite!(
    known_project_guests,
    crate::SqliteKnownProjectGuests,
    crate::known_project_guests_suite::known_project_guests_conformance_tests
);
on_sqlite!(
    watches,
    crate::SqliteWatchCatalog,
    crate::watches_suite::watches_conformance_tests
);
on_sqlite!(
    pending_drafts,
    crate::SqlitePendingDraftCatalog,
    crate::pending_drafts_suite::pending_drafts_conformance_tests
);
