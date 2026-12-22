mod memory;
pub mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;

pub use memory::InMemoryProjectCatalog;

/// The kind of the tombstone a deleted project leaves in the catalog's database.
pub const TOMBSTONE_KIND: &str = "project";

#[cfg(feature = "postgres")]
pub use postgres::PostgresProjectCatalog;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteProjectCatalog;
