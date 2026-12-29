use std::collections::HashSet;

use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::TombstonesError;

/// The tombstones a feature lays for what died, so a message about it heard late brings nothing back.
///
/// A tombstone names the kind of what died, such as `idea` or `reading-copy`, and its id.
/// A feature's remembering checks the tombstone in the transaction it writes in.
/// Personal data: none. A tombstone keeps only a kind, an id and a time.
/// Cleaned up: each feature's tombstones chore calls `forget_laid_before` once no late message can arrive any more.
#[async_trait]
pub trait Tombstones: Send + Sync {
    /// Lays a tombstone for what died at a time. A tombstone laid already keeps its first time.
    async fn lay(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), TombstonesError>;

    /// Lays a tombstone for what was forgotten at a time, or moves the time of one laid already to the later of the two.
    /// A feature uses it where forgetting can happen again after the thing came back, and its guard compares the time.
    async fn lay_again(
        &self,
        transaction: &mut Transaction,
        kind: &str,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), TombstonesError>;

    /// Those of the ids asked for, of one kind, whose tombstone is laid.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn laid_among(
        &self,
        within: Option<&mut Transaction>,
        kind: &str,
        ids: &[&str],
    ) -> Result<HashSet<String>, TombstonesError>;

    /// Whether the tombstone of one id is laid.
    async fn is_laid(
        &self,
        within: Option<&mut Transaction>,
        kind: &str,
        id: &str,
    ) -> Result<bool, TombstonesError> {
        Ok(!self.laid_among(within, kind, &[id]).await?.is_empty())
    }

    /// When the tombstone of one id was laid, or none if it is not laid.
    /// A feature whose guard compares the time with something it kept reads it here.
    async fn laid_at(
        &self,
        within: Option<&mut Transaction>,
        kind: &str,
        id: &str,
    ) -> Result<Option<OffsetDateTime>, TombstonesError>;

    /// Forgets the tombstones of every kind laid before a time, the oldest first.
    /// It forgets no more than `at_most`, and answers how many it forgot.
    async fn forget_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, TombstonesError>;
}
