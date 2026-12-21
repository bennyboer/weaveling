use async_trait::async_trait;
use thiserror::Error;
use transacting::Transaction;

use crate::aggregate::{AggregateId, AggregateType};
use crate::event::Recorded;
use crate::version::Version;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StoreError {
    #[error("{kind} {aggregate} has moved on from version {expected}")]
    Outdated {
        aggregate: AggregateId,
        kind: AggregateType,
        expected: Version,
    },
    #[error("the backend holding {kind} {aggregate} failed: {detail}")]
    Backend {
        aggregate: AggregateId,
        kind: AggregateType,
        detail: String,
    },
}

impl StoreError {
    pub fn backend(
        aggregate: &AggregateId,
        kind: AggregateType,
        detail: impl Into<String>,
    ) -> Self {
        Self::Backend {
            aggregate: aggregate.clone(),
            kind,
            detail: detail.into(),
        }
    }

    pub fn outdated(aggregate: &AggregateId, kind: AggregateType, expected: Version) -> Self {
        Self::Outdated {
            aggregate: aggregate.clone(),
            kind,
            expected,
        }
    }
}

/// Personal data: whatever the features put in their events and snapshots.
/// This can be a name, an address or what someone wrote.
/// Kept because an aggregate's events are its history.
/// Its state is built from them.
/// Cleaned up: a feature calls `forget` when it deletes an aggregate for good.
/// That removes the whole stream, snapshots included,
/// and the outbox messages of the stream that were already published.
/// `prune_through` removes the events that a newer snapshot replaced.
/// Each aggregate says when its feature forgets it.
#[async_trait]
pub trait EventStore<E>: Send + Sync {
    async fn append(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        expected: Version,
        events: &[Recorded<E>],
    ) -> Result<(), StoreError>;

    /// Reads the aggregate's events from the version given on.
    /// A caller that holds a transaction passes it, so the read sees what it wrote
    /// and needs no second connection; without one, it reads on the pool.
    async fn read_from(
        &self,
        within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
        from: Version,
    ) -> Result<Vec<Recorded<E>>, StoreError>;

    async fn read_through(
        &self,
        aggregate: &AggregateId,
        kind: AggregateType,
        from: Version,
        through: Version,
    ) -> Result<Vec<Recorded<E>>, StoreError>;

    /// The aggregate's newest snapshot, if it has one.
    /// A caller that holds a transaction passes it, so the read sees what it wrote
    /// and needs no second connection; without one, it reads on the pool.
    async fn latest_snapshot(
        &self,
        within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<Option<Recorded<E>>, StoreError>;

    async fn snapshot_at_or_before(
        &self,
        aggregate: &AggregateId,
        kind: AggregateType,
        version: Version,
    ) -> Result<Option<Recorded<E>>, StoreError>;

    async fn prune_through(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        through: Version,
    ) -> Result<(), StoreError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError>;

    /// Deletes the outbox messages of this aggregate that were already published.
    /// After this, the content of its events exists only in its own event stream.
    /// Messages not yet published are kept and still sent.
    /// `forget` does this too, so a feature calls it only for a stream it keeps.
    async fn forget_published(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError>;
}
