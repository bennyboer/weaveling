use async_trait::async_trait;
use sqlx::PgPool;
use test_harness::PostgresFixture;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::{PostgresTransactions, Transactions};

use crate::postgres;
use crate::workbench::Workbench;

/// The feature's database, laid out afresh, with a catalog over it.
struct OnPostgres<C> {
    fixture: PostgresFixture,
    transactions: PostgresTransactions,
    tombstones: PostgresTombstones,
    catalog: C,
}

impl<C> OnPostgres<C> {
    async fn over(catalog: fn(PgPool) -> C) -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool: PgPool = fixture.create_schema("comments").await;
        tombstones::postgres::migrations()
            .run(&pool)
            .await
            .expect("the tombstones should lay down beside");
        readings_support::postgres::migrations()
            .run(&pool)
            .await
            .expect("the reading copies should lay down beside");
        postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty namespace");

        Self {
            fixture,
            transactions: PostgresTransactions::new(pool.clone()),
            tombstones: PostgresTombstones::new(pool.clone()),
            catalog: catalog(pool),
        }
    }
}

macro_rules! on_postgres {
    ($module:ident, $catalog:ty, $suite:path) => {
        mod $module {
            use super::*;

            #[async_trait]
            impl Workbench for OnPostgres<$catalog> {
                type Catalog = $catalog;

                async fn setup() -> Self {
                    OnPostgres::over(<$catalog>::new).await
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

            $suite!(OnPostgres<$catalog>);
        }
    };
}

on_postgres!(
    comments,
    crate::PostgresCommentCatalog,
    crate::comments_suite::comments_conformance_tests
);
on_postgres!(
    drafts_dropped,
    crate::drafts_dropped_postgres::PostgresBeside,
    crate::drafts_dropped_suite::drafts_dropped_conformance_tests
);
on_postgres!(
    guest_names,
    crate::PostgresKnownGuests,
    crate::guest_names_suite::guest_names_conformance_tests
);
on_postgres!(
    outlines,
    crate::PostgresKnownOutlines,
    crate::outlines_suite::outlines_conformance_tests
);
on_postgres!(
    known_project_guests,
    crate::PostgresKnownProjectGuests,
    crate::known_project_guests_suite::known_project_guests_conformance_tests
);
on_postgres!(
    watches,
    crate::PostgresWatchCatalog,
    crate::watches_suite::watches_conformance_tests
);
on_postgres!(
    pending_drafts,
    crate::PostgresPendingDraftCatalog,
    crate::pending_drafts_suite::pending_drafts_conformance_tests
);
