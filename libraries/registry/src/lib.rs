mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(all(test, feature = "postgres"))]
mod postgres_tests;

#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests;

pub use memory::InMemoryRegistry;

#[cfg(feature = "postgres")]
pub use postgres::PostgresRegistry;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteRegistry;

use std::error::Error;

use async_trait::async_trait;
use thiserror::Error;
use transacting::Transaction;

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("the registry could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

/// Personal data: whatever a feature names in a key; a key may name who something belongs to,
/// as the blocks feature names whoever blocks, an account's id or an address's digest.
/// It keeps which id holds a key of a kind, such as a project's board.
/// Kept so that one key has one holder only.
/// Cleaned up: a feature releases a claim when it forgets what holds it, as the blocks feature does.
/// The other features' claims, keyed by a project or a scene alone, are not released yet.
// TODO D5: forget a claim 90 days after its holder is gone, for the features that do not release their own
#[async_trait]
pub trait Registry: Send + Sync {
    async fn claim(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        key: &str,
        id: &str,
    ) -> Result<String, RegistryError>;

    async fn holder(&self, kind: &str, key: &str) -> Result<Option<String>, RegistryError>;

    /// Lets go of a key, so that it can be claimed anew, while the id given still holds it.
    /// A key held by another id, or by none, is left as it is.
    async fn release(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        key: &str,
        id: &str,
    ) -> Result<(), RegistryError>;
}
