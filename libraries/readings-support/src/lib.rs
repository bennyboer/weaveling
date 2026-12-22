mod error;
mod hearing;
mod keeping;
mod memory;
mod parts;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use error::ReadingCopiesError;
pub use hearing::{HearsReadingCopies, KeepsReadingCopies};
pub use keeping::KnownReadingCopies;
pub use memory::InMemoryKnownReadingCopies;
pub use parts::{Opening, ReadingCopyNames, ReadingCopyOpenings};

/// The kind of the tombstone laid for a deleted reading copy, among a feature's own tombstones.
pub const TOMBSTONE_KIND: &str = "reading-copy";

#[cfg(feature = "postgres")]
pub use postgres::PostgresKnownReadingCopies;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteKnownReadingCopies;
