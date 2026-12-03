mod account_limits_memory;
#[cfg(feature = "postgres")]
mod account_limits_postgres;
#[cfg(feature = "sqlite")]
mod account_limits_sqlite;
#[cfg(test)]
mod account_limits_suite;
mod guest_readers_memory;
#[cfg(feature = "postgres")]
mod guest_readers_postgres;
#[cfg(feature = "sqlite")]
mod guest_readers_sqlite;
#[cfg(test)]
mod guest_readers_suite;
mod memory;
#[cfg(test)]
mod suite;
mod uses_memory;
#[cfg(feature = "postgres")]
mod uses_postgres;
#[cfg(feature = "sqlite")]
mod uses_sqlite;
#[cfg(test)]
mod uses_suite;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;

pub use account_limits_memory::InMemoryAccountLimits;
#[cfg(feature = "postgres")]
pub use account_limits_postgres::PostgresAccountLimits;
#[cfg(feature = "sqlite")]
pub use account_limits_sqlite::SqliteAccountLimits;
pub use guest_readers_memory::InMemoryGuestReaders;
#[cfg(feature = "postgres")]
pub use guest_readers_postgres::PostgresGuestReaders;
#[cfg(feature = "sqlite")]
pub use guest_readers_sqlite::SqliteGuestReaders;
pub use memory::InMemoryAssetCatalog;
pub use uses_memory::InMemoryAssetUses;
#[cfg(feature = "postgres")]
pub use uses_postgres::PostgresAssetUses;
#[cfg(feature = "sqlite")]
pub use uses_sqlite::SqliteAssetUses;

#[cfg(feature = "postgres")]
pub use postgres::PostgresAssetCatalog;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteAssetCatalog;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod written;
