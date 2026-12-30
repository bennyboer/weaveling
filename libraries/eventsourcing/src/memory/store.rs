use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::{Transaction, memory};

use crate::aggregate::{AggregateId, AggregateType};
use crate::codec::Codec;
use crate::event::Recorded;
use crate::memory::SnapshottedEvents;
use crate::message_mapping::MessageMapping;
use crate::store::{EventStore, StoreError};
use crate::version::Version;
use outbox::{InMemoryOutbox, Origin};

pub(super) type Streams<E> = HashMap<(AggregateId, AggregateType), Vec<Recorded<E>>>;

type Ended = HashMap<(AggregateId, AggregateType), OffsetDateTime>;

/// An event store kept in memory.
/// A snapshot of it keeps the streams, but not when an aggregate ended,
/// so a stream put back from a snapshot is not forgotten for having ended.
pub struct InMemoryEventStore<E> {
    streams: Arc<RwLock<Streams<E>>>,
    ended: Arc<RwLock<Ended>>,
    enqueuing: Option<Enqueuing<E>>,
}

struct Enqueuing<E> {
    outbox: Arc<InMemoryOutbox>,
    message_for: MessageMapping<E>,
}

impl<E> InMemoryEventStore<E> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enqueuing_to(outbox: Arc<InMemoryOutbox>, message_for: MessageMapping<E>) -> Self {
        Self {
            streams: Arc::new(RwLock::new(HashMap::new())),
            ended: Arc::default(),
            enqueuing: Some(Enqueuing {
                outbox,
                message_for,
            }),
        }
    }

    /// This store as a part of a snapshot, its events written through `codec`.
    pub fn snapshotted(&self, codec: Codec<E>) -> SnapshottedEvents<E> {
        SnapshottedEvents {
            streams: self.streams.clone(),
            codec,
        }
    }

    fn enqueue(&self, transaction: &mut Transaction, events: &[Recorded<E>]) {
        let Some(enqueuing) = &self.enqueuing else {
            return;
        };

        for happened in events {
            if let Some(message) = (enqueuing.message_for)(happened) {
                enqueuing.outbox.enqueue_after_commit(
                    transaction,
                    Origin {
                        aggregate: happened.metadata.aggregate.as_str(),
                        kind: happened.metadata.kind.as_str(),
                        version: Some(happened.metadata.version.count()),
                    },
                    message,
                );
            }
        }
    }

    fn undo_on_rollback(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        restore: impl FnOnce(&mut Streams<E>) + Send + 'static,
    ) -> Result<(), StoreError>
    where
        E: Send + Sync + 'static,
    {
        let streams = self.streams.clone();

        memory::undo_on_rollback(transaction, move || {
            restore(&mut streams.write().expect("event store lock poisoned"));
        })
        .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))
    }

    fn change_ended(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        change: impl FnOnce(&mut Ended, (AggregateId, AggregateType)),
    ) -> Result<(), StoreError> {
        let key = (aggregate.clone(), kind);
        let mut ended = self.ended.write().expect("event store lock poisoned");
        let before = ended.get(&key).copied();
        let restored = self.ended.clone();
        let undone = key.clone();
        memory::undo_on_rollback(transaction, move || {
            let mut ended = restored.write().expect("event store lock poisoned");
            match before {
                Some(at) => ended.insert(undone, at),
                None => ended.remove(&undone),
            };
        })
        .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))?;
        change(&mut ended, key);

        Ok(())
    }

    fn read(&self) -> RwLockReadGuard<'_, Streams<E>> {
        self.streams.read().expect("event store lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Streams<E>> {
        self.streams.write().expect("event store lock poisoned")
    }
}

impl<E> Default for InMemoryEventStore<E> {
    fn default() -> Self {
        Self {
            streams: Arc::new(RwLock::new(HashMap::new())),
            ended: Arc::default(),
            enqueuing: None,
        }
    }
}

fn reached<E>(stream: Option<&Vec<Recorded<E>>>) -> Version {
    stream
        .and_then(|events| events.last())
        .map(|last| last.metadata.version)
        .unwrap_or(Version::ZERO)
}

#[async_trait]
impl<E> EventStore<E> for InMemoryEventStore<E>
where
    E: Clone + Send + Sync + 'static,
{
    async fn append(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        expected: Version,
        events: &[Recorded<E>],
    ) -> Result<(), StoreError> {
        let key = (aggregate.clone(), kind);
        {
            let mut streams = self.write();
            if reached(streams.get(&key)) != expected {
                return Err(StoreError::outdated(aggregate, kind, expected));
            }

            let before = streams.get(&key).map(Vec::len);
            let undone = key.clone();
            self.undo_on_rollback(transaction, aggregate, kind, move |streams| match before {
                Some(before) => {
                    if let Some(stream) = streams.get_mut(&undone) {
                        stream.truncate(before);
                    }
                }
                None => {
                    streams.remove(&undone);
                }
            })?;
            streams
                .entry(key)
                .or_default()
                .extend(events.iter().cloned());
        }
        self.enqueue(transaction, events);

        Ok(())
    }

    async fn read_from(
        &self,
        _within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
        from: Version,
    ) -> Result<Vec<Recorded<E>>, StoreError> {
        self.read_through(aggregate, kind, from, Version::of(u64::MAX))
            .await
    }

    async fn read_through(
        &self,
        aggregate: &AggregateId,
        kind: AggregateType,
        from: Version,
        through: Version,
    ) -> Result<Vec<Recorded<E>>, StoreError> {
        let streams = self.read();

        Ok(streams
            .get(&(aggregate.clone(), kind))
            .map(|events| {
                events
                    .iter()
                    .filter(|entry| {
                        entry.metadata.version >= from && entry.metadata.version <= through
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default())
    }

    async fn latest_snapshot(
        &self,
        _within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<Option<Recorded<E>>, StoreError> {
        self.snapshot_at_or_before(aggregate, kind, Version::of(u64::MAX))
            .await
    }

    async fn snapshot_at_or_before(
        &self,
        aggregate: &AggregateId,
        kind: AggregateType,
        version: Version,
    ) -> Result<Option<Recorded<E>>, StoreError> {
        let streams = self.read();

        Ok(streams
            .get(&(aggregate.clone(), kind))
            .and_then(|events| {
                events
                    .iter()
                    .rev()
                    .find(|entry| entry.metadata.is_snapshot && entry.metadata.version <= version)
            })
            .cloned())
    }

    async fn prune_through(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        through: Version,
    ) -> Result<(), StoreError> {
        let key = (aggregate.clone(), kind);
        let mut streams = self.write();
        let Some(events) = streams.get_mut(&key) else {
            return Ok(());
        };

        let whole = events.clone();
        self.undo_on_rollback(transaction, aggregate, kind, move |streams| {
            streams.insert(key, whole);
        })?;
        events.retain(|entry| entry.metadata.version > through);

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError> {
        self.forget_published(transaction, aggregate, kind).await?;
        self.mark_going_on(transaction, aggregate, kind).await?;
        let key = (aggregate.clone(), kind);
        let mut streams = self.write();
        let Some(whole) = streams.get(&key).cloned() else {
            return Ok(());
        };

        let undone = key.clone();
        self.undo_on_rollback(transaction, aggregate, kind, move |streams| {
            streams.insert(undone, whole);
        })?;
        streams.remove(&key);

        Ok(())
    }

    async fn mark_ended(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        self.change_ended(transaction, aggregate, kind, |ended, key| {
            ended.entry(key).or_insert(at);
        })
    }

    async fn mark_going_on(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError> {
        self.change_ended(transaction, aggregate, kind, |ended, key| {
            ended.remove(&key);
        })
    }

    async fn ended_at(
        &self,
        _within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<Option<OffsetDateTime>, StoreError> {
        let ended = self.ended.read().expect("event store lock poisoned");

        Ok(ended.get(&(aggregate.clone(), kind)).copied())
    }

    async fn ended_before(
        &self,
        kind: AggregateType,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<AggregateId>, StoreError> {
        let ended = self.ended.read().expect("event store lock poisoned");
        let mut due: Vec<_> = ended
            .iter()
            .filter(|((_, of), at)| *of == kind && **at < before)
            .map(|((aggregate, _), at)| (*at, aggregate.clone()))
            .collect();
        due.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| left.1.as_str().cmp(right.1.as_str()))
        });
        let at_most = usize::try_from(at_most).unwrap_or(usize::MAX);

        Ok(due
            .into_iter()
            .take(at_most)
            .map(|(_, aggregate)| aggregate)
            .collect())
    }

    async fn streams(
        &self,
        kind: AggregateType,
        after: Option<&AggregateId>,
        at_most: u64,
    ) -> Result<Vec<AggregateId>, StoreError> {
        let streams = self.streams.read().expect("event store lock poisoned");
        let after = after.map_or("", AggregateId::as_str);
        let mut found: Vec<_> = streams
            .iter()
            .filter(|((aggregate, of), events)| {
                *of == kind && aggregate.as_str() > after && !events.is_empty()
            })
            .map(|((aggregate, _), _)| aggregate.clone())
            .collect();
        found.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        found.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));

        Ok(found)
    }

    async fn forget_published(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError> {
        if let Some(enqueuing) = &self.enqueuing {
            enqueuing.outbox.forget_published_after_commit(
                transaction,
                aggregate.as_str(),
                kind.as_str(),
            );
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use clock::SystemClock;
    use messaging::FakePublisher;
    use outbox::Outbox;

    use super::*;
    use transactions::{InMemoryTransactions, Transactions};

    use crate::testing::Workbench;
    use crate::testing::sample;
    use crate::testing::sample::SampleEvent;

    struct InMemory {
        store: InMemoryEventStore<SampleEvent>,
        transactions: InMemoryTransactions,
        outbox: Arc<InMemoryOutbox>,
        publisher: Arc<FakePublisher>,
    }

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryEventStore<SampleEvent>;

        async fn setup() -> Self {
            let publisher = Arc::new(FakePublisher::default());
            let outbox = Arc::new(InMemoryOutbox::new(
                publisher.clone(),
                Arc::new(SystemClock),
            ));

            Self {
                store: InMemoryEventStore::enqueuing_to(outbox.clone(), sample::message_for),
                transactions: InMemoryTransactions::new(),
                outbox,
                publisher,
            }
        }

        fn store(&self) -> &Self::Store {
            &self.store
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn waiting(&self) -> Vec<String> {
            self.outbox
                .deliver(1_000)
                .await
                .expect("an outbox in memory always delivers");

            self.publisher
                .heard()
                .iter()
                .map(|message| message.routing.to_string())
                .collect()
        }

        async fn publish_waiting(&self) {
            self.outbox
                .deliver(1_000)
                .await
                .expect("an outbox in memory always delivers");
        }

        async fn kept_published(&self) -> Vec<String> {
            self.outbox.kept_published()
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
