use async_trait::async_trait;
use sqlx::PgPool;
use test_harness::PostgresFixture;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::{PostgresTransactions, Transactions};

use crate::postgres;
use crate::suite::Workbench;

/// The feature's database, laid out afresh, with a catalog over it.
struct OnPostgres<C> {
    fixture: PostgresFixture,
    transactions: PostgresTransactions,
    catalog: C,
    tombstones: PostgresTombstones,
}

impl<C> OnPostgres<C> {
    async fn over(catalog: fn(PgPool) -> C) -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool: PgPool = fixture.create_schema("readings").await;
        for migrations in [
            postgres::migrations(),
            tombstones::postgres::migrations(),
            outline_support::postgres::migrations(),
            trash_support::postgres::migrations(),
        ] {
            migrations
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");
        }

        Self {
            fixture,
            transactions: PostgresTransactions::new(pool.clone()),
            catalog: catalog(pool.clone()),
            tombstones: PostgresTombstones::new(pool),
        }
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

mod texts {
    use super::*;
    use crate::scene_texts_postgres::PostgresKnownSceneTexts;

    #[async_trait]
    impl Workbench for OnPostgres<PostgresKnownSceneTexts> {
        type Catalog = PostgresKnownSceneTexts;

        async fn setup() -> Self {
            OnPostgres::over(PostgresKnownSceneTexts::new).await
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            OnPostgres::transactions(self)
        }

        async fn cleanup(self) {
            OnPostgres::cleanup(self).await;
        }
    }

    crate::scene_texts_suite::scene_texts_conformance_tests!(OnPostgres<PostgresKnownSceneTexts>);
}

mod outlines {
    use super::*;
    use crate::outline_postgres::PostgresKnownWorks;

    #[async_trait]
    impl Workbench for OnPostgres<PostgresKnownWorks> {
        type Catalog = PostgresKnownWorks;

        async fn setup() -> Self {
            OnPostgres::over(PostgresKnownWorks::new).await
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            OnPostgres::transactions(self)
        }

        async fn cleanup(self) {
            OnPostgres::cleanup(self).await;
        }
    }

    crate::outline_suite::outline_conformance_tests!(OnPostgres<PostgresKnownWorks>);
}

mod copies {
    use super::*;
    use crate::copies_postgres::PostgresReadingCopyCatalog;

    #[async_trait]
    impl Workbench for OnPostgres<PostgresReadingCopyCatalog> {
        type Catalog = PostgresReadingCopyCatalog;

        async fn setup() -> Self {
            OnPostgres::over(PostgresReadingCopyCatalog::new).await
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            OnPostgres::transactions(self)
        }

        async fn cleanup(self) {
            OnPostgres::cleanup(self).await;
        }
    }

    crate::copies_suite::copies_conformance_tests!(OnPostgres<PostgresReadingCopyCatalog>);
}

mod contents {
    use super::*;
    use crate::contents_postgres::PostgresReadingCopyContents;

    #[async_trait]
    impl Workbench for OnPostgres<PostgresReadingCopyContents> {
        type Catalog = PostgresReadingCopyContents;

        async fn setup() -> Self {
            OnPostgres::over(PostgresReadingCopyContents::new).await
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            OnPostgres::transactions(self)
        }

        async fn cleanup(self) {
            OnPostgres::cleanup(self).await;
        }
    }

    crate::contents_suite::contents_conformance_tests!(OnPostgres<PostgresReadingCopyContents>);
}
