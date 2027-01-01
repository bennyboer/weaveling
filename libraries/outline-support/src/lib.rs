mod error;
mod keeping;
mod kept;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use error::OutlinesError;
pub use keeping::{KnownOutlines, OutlinedSection, ToldSection, nested};
pub use memory::InMemoryKnownOutlines;

/// The kind of the tombstone laid for a work whose outline was forgotten, among a feature's own tombstones.
pub const TOMBSTONE_KIND: &str = "outline";

#[cfg(feature = "postgres")]
pub use postgres::PostgresKnownOutlines;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteKnownOutlines;
