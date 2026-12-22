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

#[cfg(any(feature = "postgres", feature = "sqlite"))]
use time::OffsetDateTime;

pub use error::AccountsError;
pub use hearing::{HearsAccountNames, KeepsAccountNames};
pub use keeping::KnownAccounts;
pub use memory::InMemoryAccountPeople;
pub use parts::{AccountAddresses, AccountLanguages, AccountNames, AccountPeople, Person};

#[cfg(feature = "postgres")]
pub use postgres::PostgresAccountPeople;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteAccountPeople;

/// A moment as the microseconds since the Unix epoch, as the tombstones keep it.
#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn in_microseconds(at: OffsetDateTime) -> i64 {
    i64::try_from(at.unix_timestamp_nanos() / 1_000).expect("a moment fits a signed 64-bit column")
}
