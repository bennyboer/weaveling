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

pub use error::AccountsError;
pub use hearing::{HearsAccountNames, KeepsAccountNames};
pub use keeping::KnownAccounts;
pub use memory::InMemoryAccountPeople;
pub use parts::{AccountAddresses, AccountLanguages, AccountNames, AccountPeople, Person};

/// The kind of the tombstone laid for a deleted account, among a feature's own tombstones.
pub const TOMBSTONE_KIND: &str = "account";

#[cfg(feature = "postgres")]
pub use postgres::PostgresAccountPeople;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteAccountPeople;
