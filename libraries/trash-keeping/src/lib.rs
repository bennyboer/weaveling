mod memory;
mod purging;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use memory::InMemoryTrash;
pub use purging::{PURGED_AT_MOST, Purge, PurgeTheTrash};

#[cfg(feature = "postgres")]
pub use postgres::PostgresTrash;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteTrash;

use async_trait::async_trait;
use thiserror::Error;
use time::{Duration, OffsetDateTime};
use transactions::{Failure, Transaction};

/// How long something lies in the trash before it is deleted for good.
/// It is the same for every kind, as the UI promises 30 days wherever something is deleted.
pub const KEPT_IN_THE_TRASH_FOR: Duration = Duration::days(30);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Trashed {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Error)]
pub enum TrashError {
    #[error("the trash could not be reached: {0}")]
    Unreachable(String),
    #[error(transparent)]
    Transacting(#[from] Failure),
}

/// Personal data: the id of each thing in the trash, which can be an account's id.
/// It also keeps the thing's kind, and until when it stays in the trash.
/// Kept so that a thing can be taken out again until its time is over.
/// It also tells when the thing is due to be purged.
/// Cleaned up: `take_out` removes a thing that is restored.
/// `PurgeTheTrash` deletes a thing whose time is over and takes it out.
/// Its chores are `purge-the-projects-trash`, `purge-the-ideas-trash`, `purge-the-scenes-trash` and `sweep-deleted-accounts`.
#[async_trait]
pub trait Trash: Send + Sync {
    async fn put_into(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        until: OffsetDateTime,
    ) -> Result<(), TrashError>;

    async fn take_out(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
    ) -> Result<bool, TrashError>;

    async fn due(&self, at: OffsetDateTime, at_most: u64) -> Result<Vec<Trashed>, TrashError>;
}
