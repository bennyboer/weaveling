mod error;
mod forgetting;
mod memory;
#[cfg(test)]
mod suite;
mod tombstones;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
use time::OffsetDateTime;

pub use error::TombstonesError;
pub use forgetting::{ForgetOldTombstones, TOMBSTONES_EACH_BATCH, TOMBSTONES_KEPT_FOR};
pub use memory::InMemoryTombstones;
pub use tombstones::Tombstones;

#[cfg(feature = "postgres")]
pub use postgres::PostgresTombstones;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteTombstones;

/// A moment the tombstones keep as microseconds since the Unix epoch.
#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn from_microseconds(micros: i64) -> Result<OffsetDateTime, TombstonesError> {
    clock::from_microseconds(micros)
        .ok_or_else(|| TombstonesError::Backend("a moment out of every range was kept".into()))
}
