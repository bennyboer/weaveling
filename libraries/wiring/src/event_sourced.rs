use std::sync::Arc;

use eventsourcing::{Event, EventStore, InMemoryEventStore, MessageMapping};
use outbox::{InMemoryOutbox, Outbox};
use snapshots::Snapshots;
use transacting::Transactions;

use crate::Context;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
use eventsourcing::Codec;
#[cfg(feature = "postgres")]
use eventsourcing::PostgresEventStore;
#[cfg(feature = "sqlite")]
use eventsourcing::SqliteEventStore;
#[cfg(feature = "postgres")]
use outbox::PostgresOutbox;
#[cfg(feature = "sqlite")]
use outbox::SqliteOutbox;
#[cfg(feature = "postgres")]
use transacting::PostgresTransactions;
#[cfg(feature = "sqlite")]
use transacting::SqliteTransactions;

pub struct EventSourced<E> {
    pub events: Arc<dyn EventStore<E>>,
    pub transactions: Arc<dyn Transactions>,
    pub outbox: Arc<dyn Outbox>,
}

impl<E> EventSourced<E>
where
    E: Event + Clone + Send + Sync + 'static,
{
    /// Events kept in memory, written in transactions `snapshots` hand out if there are any.
    pub fn in_memory(
        message_for: MessageMapping<E>,
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Self {
        let outbox = Arc::new(InMemoryOutbox::new(
            context.messaging.publisher.clone(),
            context.clock.clone(),
        ));

        Self {
            events: Arc::new(InMemoryEventStore::enqueuing_to(
                outbox.clone(),
                message_for,
            )),
            transactions: Arc::new(::snapshots::transactions(snapshots)),
            outbox,
        }
    }

    #[cfg(feature = "postgres")]
    pub fn on_postgres(
        pool: &sqlx::PgPool,
        codec: Codec<E>,
        message_for: MessageMapping<E>,
        context: &Context,
    ) -> Self {
        Self {
            events: Arc::new(PostgresEventStore::new(pool.clone(), codec, message_for)),
            transactions: Arc::new(PostgresTransactions::new(pool.clone())),
            outbox: Arc::new(PostgresOutbox::new(
                pool.clone(),
                context.messaging.publisher.clone(),
                context.clock.clone(),
            )),
        }
    }

    #[cfg(feature = "sqlite")]
    pub fn on_sqlite(
        pool: &sqlx::SqlitePool,
        codec: Codec<E>,
        message_for: MessageMapping<E>,
        context: &Context,
    ) -> Self {
        Self {
            events: Arc::new(SqliteEventStore::new(pool.clone(), codec, message_for)),
            transactions: Arc::new(SqliteTransactions::new(pool.clone())),
            outbox: Arc::new(SqliteOutbox::new(
                pool.clone(),
                context.messaging.publisher.clone(),
                context.clock.clone(),
            )),
        }
    }
}
