mod ending;
mod reading;
mod rows;
mod schema;
mod snapshots;
mod streams;
mod writing;

#[cfg(test)]
mod tests;

use crate::message_mapping::MessageMapping;
use crate::stored_agent as agent;
pub use schema::migrations;

use async_trait::async_trait;
use sqlx::PgPool;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::aggregate::{AggregateId, AggregateType};
use crate::codec::Codec;
use crate::event::{Event, Recorded};
use crate::store::{EventStore, StoreError};
use crate::version::Version;

pub struct PostgresEventStore<E> {
    pool: PgPool,
    codec: Codec<E>,
    message_for: MessageMapping<E>,
}

impl<E> PostgresEventStore<E> {
    pub fn new(pool: PgPool, codec: Codec<E>, message_for: MessageMapping<E>) -> Self {
        Self {
            pool,
            codec,
            message_for,
        }
    }
}

fn as_bigint(version: Version) -> i64 {
    i64::try_from(version.count())
        .expect("no stream reaches nine quintillion events, so a version past i64::MAX is a bug")
}

#[async_trait]
impl<E> EventStore<E> for PostgresEventStore<E>
where
    E: Event + Send + Sync,
{
    async fn append(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        expected: Version,
        events: &[Recorded<E>],
    ) -> Result<(), StoreError> {
        self.append(transaction, aggregate, kind, expected, events)
            .await
    }

    async fn read_from(
        &self,
        within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
        from: Version,
    ) -> Result<Vec<Recorded<E>>, StoreError> {
        self.read_from(within, aggregate, kind, from).await
    }

    async fn read_through(
        &self,
        aggregate: &AggregateId,
        kind: AggregateType,
        from: Version,
        through: Version,
    ) -> Result<Vec<Recorded<E>>, StoreError> {
        self.read_through(aggregate, kind, from, through).await
    }

    async fn latest_snapshot(
        &self,
        within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<Option<Recorded<E>>, StoreError> {
        self.latest_snapshot(within, aggregate, kind).await
    }

    async fn snapshot_at_or_before(
        &self,
        aggregate: &AggregateId,
        kind: AggregateType,
        version: Version,
    ) -> Result<Option<Recorded<E>>, StoreError> {
        self.snapshot_at_or_before(aggregate, kind, version).await
    }

    async fn prune_through(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        through: Version,
    ) -> Result<(), StoreError> {
        self.prune_through(transaction, aggregate, kind, through)
            .await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError> {
        self.forget_stream(transaction, aggregate, kind).await?;
        self.mark_going_on(transaction, aggregate, kind).await?;
        self.forget_published(transaction, aggregate, kind).await
    }

    async fn mark_ended(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        self.mark_ended(transaction, aggregate, kind, at).await
    }

    async fn mark_going_on(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError> {
        self.mark_going_on(transaction, aggregate, kind).await
    }

    async fn ended_at(
        &self,
        within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<Option<OffsetDateTime>, StoreError> {
        self.ended_at(within, aggregate, kind).await
    }

    async fn ended_before(
        &self,
        kind: AggregateType,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<AggregateId>, StoreError> {
        self.ended_before(kind, before, at_most).await
    }

    async fn streams(
        &self,
        kind: AggregateType,
        after: Option<&AggregateId>,
        at_most: u64,
    ) -> Result<Vec<AggregateId>, StoreError> {
        self.streams(kind, after, at_most).await
    }

    async fn forget_published(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError> {
        outbox::postgres::forget_published(transaction, aggregate.as_str(), kind.as_str())
            .await
            .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))
    }
}
