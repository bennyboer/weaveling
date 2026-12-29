use std::collections::HashSet;

use async_trait::async_trait;
use transactions::Transaction;

use crate::KnownTrashError;

/// What a feature heard lies in another feature's trash, so it can leave those things out of what it shows.
///
/// A thing is named by its kind, such as `scene`, and its id.
/// Whether it lies in the trash is told at the thing's own version, so a late message cannot undo a newer one.
/// A thing whose tombstone of the same kind is laid is gone for good, and nothing is noted of it any more.
/// Personal data: none. It keeps only a kind, an id, whether the thing lies in the trash and a version.
/// Cleaned up: the feature forgets a thing once it hears the thing was deleted for good.
#[async_trait]
pub trait KnownTrash: Send + Sync {
    /// Notes whether a thing lies in the trash, as told at its version.
    /// What was told at an older version than the last, or of a thing gone for good, is not noted.
    /// Returns whether it was.
    async fn note(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        in_the_trash: bool,
        version: u64,
    ) -> Result<bool, KnownTrashError>;

    /// Those of the ids asked for, of one kind, that lie in the trash.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn in_the_trash_among(
        &self,
        within: Option<&mut Transaction>,
        kind: &str,
        ids: &[&str],
    ) -> Result<HashSet<String>, KnownTrashError>;

    /// Forgets what was heard of a thing deleted for good.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
    ) -> Result<(), KnownTrashError>;
}
