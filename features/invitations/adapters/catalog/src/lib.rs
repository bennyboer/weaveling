mod invitations_memory;
pub mod invitations_suite;
mod keys_memory;

pub use blocks_support::InMemoryKeptBlocks;
pub use invitations_memory::InMemoryInvitationCatalog;
pub use keys_memory::InMemoryTokenKeys;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept;

#[cfg(feature = "postgres")]
mod invitations_postgres;
#[cfg(feature = "postgres")]
mod keys_postgres;
#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;
#[cfg(feature = "postgres")]
pub use blocks_support::PostgresKeptBlocks;
#[cfg(feature = "postgres")]
pub use invitations_postgres::PostgresInvitationCatalog;
#[cfg(feature = "postgres")]
pub use keys_postgres::PostgresTokenKeys;

#[cfg(feature = "sqlite")]
mod invitations_sqlite;
#[cfg(feature = "sqlite")]
mod keys_sqlite;
#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;
#[cfg(feature = "sqlite")]
pub use blocks_support::SqliteKeptBlocks;
#[cfg(feature = "sqlite")]
pub use invitations_sqlite::SqliteInvitationCatalog;
#[cfg(feature = "sqlite")]
pub use keys_sqlite::SqliteTokenKeys;
