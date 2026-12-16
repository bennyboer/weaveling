#[cfg(any(feature = "postgres", feature = "sqlite"))]
mod columns;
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

pub use memory::{InMemoryBlockCatalog, InMemoryKnownAccounts, InMemoryKnownProjects};

#[cfg(feature = "postgres")]
pub use postgres::{PostgresBlockCatalog, PostgresKnownAccounts, PostgresKnownProjects};

#[cfg(feature = "sqlite")]
pub use sqlite::{SqliteBlockCatalog, SqliteKnownAccounts, SqliteKnownProjects};
