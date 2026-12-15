mod kept_blocks_memory;
pub mod kept_blocks_suite;
mod keys;
mod memory;
pub mod suite;

pub use kept_blocks_memory::InMemoryKeptBlocks;
pub use keys::InMemoryTokenKeys;
pub use memory::InMemoryInvitationCatalog;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept_blocks_columns;
#[cfg(feature = "postgres")]
mod kept_blocks_postgres;
#[cfg(feature = "sqlite")]
mod kept_blocks_sqlite;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod outcome;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod scope;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;
#[cfg(feature = "postgres")]
pub use kept_blocks_postgres::PostgresKeptBlocks;
#[cfg(feature = "postgres")]
pub use postgres::{PostgresInvitationCatalog, PostgresTokenKeys};

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;
#[cfg(feature = "sqlite")]
pub use kept_blocks_sqlite::SqliteKeptBlocks;
#[cfg(feature = "sqlite")]
pub use sqlite::{SqliteInvitationCatalog, SqliteTokenKeys};
