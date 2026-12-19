mod contents_memory;
mod copies_memory;
mod outline_memory;
mod scene_texts_memory;

#[cfg(test)]
mod contents_suite;
#[cfg(test)]
mod copies_suite;
#[cfg(test)]
mod outline_suite;
#[cfg(test)]
mod scene_texts_suite;
#[cfg(test)]
mod suite;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept;

#[cfg(feature = "postgres")]
mod contents_postgres;
#[cfg(feature = "postgres")]
mod copies_postgres;
#[cfg(feature = "postgres")]
mod outline_postgres;
#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;
#[cfg(feature = "postgres")]
mod scene_texts_postgres;

#[cfg(feature = "sqlite")]
mod contents_sqlite;
#[cfg(feature = "sqlite")]
mod copies_sqlite;
#[cfg(feature = "sqlite")]
mod outline_sqlite;
#[cfg(feature = "sqlite")]
mod scene_texts_sqlite;
#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;

pub use contents_memory::InMemoryReadingCopyContents;
pub use copies_memory::InMemoryReadingCopyCatalog;
pub use outline_memory::InMemoryOutlineCatalog;
pub use scene_texts_memory::InMemorySceneTextCatalog;

#[cfg(feature = "postgres")]
pub use contents_postgres::PostgresReadingCopyContents;
#[cfg(feature = "postgres")]
pub use copies_postgres::PostgresReadingCopyCatalog;
#[cfg(feature = "postgres")]
pub use outline_postgres::PostgresOutlineCatalog;
#[cfg(feature = "postgres")]
pub use scene_texts_postgres::PostgresSceneTextCatalog;

#[cfg(feature = "sqlite")]
pub use contents_sqlite::SqliteReadingCopyContents;
#[cfg(feature = "sqlite")]
pub use copies_sqlite::SqliteReadingCopyCatalog;
#[cfg(feature = "sqlite")]
pub use outline_sqlite::SqliteOutlineCatalog;
#[cfg(feature = "sqlite")]
pub use scene_texts_sqlite::SqliteSceneTextCatalog;
