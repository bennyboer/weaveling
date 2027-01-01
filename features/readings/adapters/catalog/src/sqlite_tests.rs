use async_trait::async_trait;
use sqlx::SqlitePool;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::suite::Workbench;

/// The feature's database, laid out afresh, with a catalog over it.
struct OnSqlite<C> {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    catalog: C,
    tombstones: SqliteTombstones,
}

impl<C> OnSqlite<C> {
    async fn over(catalog: fn(SqlitePool) -> C) -> Self {
        let fixture = SqliteFixture::setup();
        let pool: SqlitePool = fixture.create_database("readings").await;
        for migrations in [
            sqlite::migrations(),
            tombstones::sqlite::migrations(),
            outline_support::sqlite::migrations(),
            trash_support::sqlite::migrations(),
        ] {
            migrations
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");
        }

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            catalog: catalog(pool.clone()),
            tombstones: SqliteTombstones::new(pool),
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
    use crate::scene_texts_sqlite::SqliteKnownSceneTexts;

    #[async_trait]
    impl Workbench for OnSqlite<SqliteKnownSceneTexts> {
        type Catalog = SqliteKnownSceneTexts;

        async fn setup() -> Self {
            OnSqlite::over(SqliteKnownSceneTexts::new).await
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            OnSqlite::transactions(self)
        }

        async fn cleanup(self) {
            OnSqlite::cleanup(self).await;
        }
    }

    crate::scene_texts_suite::scene_texts_conformance_tests!(OnSqlite<SqliteKnownSceneTexts>);
}

mod outlines {
    use super::*;
    use crate::outline_sqlite::SqliteKnownWorks;

    #[async_trait]
    impl Workbench for OnSqlite<SqliteKnownWorks> {
        type Catalog = SqliteKnownWorks;

        async fn setup() -> Self {
            OnSqlite::over(SqliteKnownWorks::new).await
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            OnSqlite::transactions(self)
        }

        async fn cleanup(self) {
            OnSqlite::cleanup(self).await;
        }
    }

    crate::outline_suite::outline_conformance_tests!(OnSqlite<SqliteKnownWorks>);
}

mod copies {
    use super::*;
    use crate::copies_sqlite::SqliteReadingCopyCatalog;

    #[async_trait]
    impl Workbench for OnSqlite<SqliteReadingCopyCatalog> {
        type Catalog = SqliteReadingCopyCatalog;

        async fn setup() -> Self {
            OnSqlite::over(SqliteReadingCopyCatalog::new).await
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            OnSqlite::transactions(self)
        }

        async fn cleanup(self) {
            OnSqlite::cleanup(self).await;
        }
    }

    crate::copies_suite::copies_conformance_tests!(OnSqlite<SqliteReadingCopyCatalog>);
}

mod contents {
    use super::*;
    use crate::contents_sqlite::SqliteReadingCopyContents;

    #[async_trait]
    impl Workbench for OnSqlite<SqliteReadingCopyContents> {
        type Catalog = SqliteReadingCopyContents;

        async fn setup() -> Self {
            OnSqlite::over(SqliteReadingCopyContents::new).await
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            OnSqlite::transactions(self)
        }

        async fn cleanup(self) {
            OnSqlite::cleanup(self).await;
        }
    }

    crate::contents_suite::contents_conformance_tests!(OnSqlite<SqliteReadingCopyContents>);
}
