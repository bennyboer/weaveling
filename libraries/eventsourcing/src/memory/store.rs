use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use transacting::{Transaction, memory};

use crate::aggregate::{AggregateId, AggregateType};
use crate::event::Recorded;
use crate::message_mapping::MessageMapping;
use crate::store::{EventStore, StoreError};
use crate::version::Version;
use outbox::{InMemoryOutbox, Origin};

type Streams<E> = HashMap<(AggregateId, AggregateType), Vec<Recorded<E>>>;

pub struct InMemoryEventStore<E> {
    streams: Arc<RwLock<Streams<E>>>,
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
            enqueuing: Some(Enqueuing {
                outbox,
                message_for,
            }),
        }
    }

    fn enqueue(&self, transaction: &mut Transaction, events: &[Recorded<E>]) {
        let Some(enqueuing) = &self.enqueuing else {
            return;
        };

        for happened in events {
            if let Some(message) = (enqueuing.message_for)(happened) {
                enqueuing.outbox.enqueue_after_commit_from(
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
        aggregate: &AggregateId,
        kind: AggregateType,
        from: Version,
    ) -> Result<Vec<Recorded<E>>, StoreError> {
        self.read_through(aggregate, kind, from, Version::of(u64::MAX))
            .await
    }

    async fn read_from_within(
        &self,
        _transaction: &mut Transaction,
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
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<Option<Recorded<E>>, StoreError> {
        self.snapshot_at_or_before(aggregate, kind, Version::of(u64::MAX))
            .await
    }

    async fn latest_snapshot_within(
        &self,
        _transaction: &mut Transaction,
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
    use transacting::{InMemoryTransactions, Transactions};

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
