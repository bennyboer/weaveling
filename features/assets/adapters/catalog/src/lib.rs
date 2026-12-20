mod account_limits_memory;
mod catalog_memory;
mod uses_memory;

#[cfg(test)]
mod account_limits_suite;
#[cfg(test)]
mod catalog_suite;
#[cfg(test)]
mod uses_suite;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod kept;

#[cfg(feature = "postgres")]
mod account_limits_postgres;
#[cfg(feature = "postgres")]
mod catalog_postgres;
#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(feature = "postgres")]
mod uses_postgres;

#[cfg(feature = "sqlite")]
mod account_limits_sqlite;
#[cfg(feature = "sqlite")]
mod catalog_sqlite;
#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(feature = "sqlite")]
mod uses_sqlite;

pub use account_limits_memory::InMemoryAccountLimits;
pub use catalog_memory::InMemoryAssetCatalog;
pub use uses_memory::InMemoryAssetUses;

#[cfg(feature = "postgres")]
pub use account_limits_postgres::PostgresAccountLimits;
#[cfg(feature = "postgres")]
pub use catalog_postgres::PostgresAssetCatalog;
#[cfg(feature = "postgres")]
pub use uses_postgres::PostgresAssetUses;

#[cfg(feature = "sqlite")]
pub use account_limits_sqlite::SqliteAccountLimits;
#[cfg(feature = "sqlite")]
pub use catalog_sqlite::SqliteAssetCatalog;
#[cfg(feature = "sqlite")]
pub use uses_sqlite::SqliteAssetUses;
