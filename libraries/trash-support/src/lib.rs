mod error;
mod known_trash;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use error::KnownTrashError;
pub use known_trash::KnownTrash;
pub use memory::InMemoryKnownTrash;

#[cfg(feature = "postgres")]
pub use postgres::PostgresKnownTrash;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteKnownTrash;
