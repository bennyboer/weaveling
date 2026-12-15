mod kept_blocks_memory;
pub mod kept_blocks_suite;
mod keys;
mod memory;
pub mod suite;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept_blocks_columns;
#[cfg(feature = "postgres")]
mod kept_blocks_postgres;
#[cfg(feature = "sqlite")]
mod kept_blocks_sqlite;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;

pub use kept_blocks_memory::InMemoryKeptBlocks;
pub use keys::InMemoryAddressKeys;
pub use memory::InMemoryNoticeCatalog;

#[cfg(feature = "postgres")]
pub use kept_blocks_postgres::PostgresKeptBlocks;
#[cfg(feature = "postgres")]
pub use postgres::{PostgresAddressKeys, PostgresNoticeCatalog};

#[cfg(feature = "sqlite")]
pub use kept_blocks_sqlite::SqliteKeptBlocks;
#[cfg(feature = "sqlite")]
pub use sqlite::{SqliteAddressKeys, SqliteNoticeCatalog};
