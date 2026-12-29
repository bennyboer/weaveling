use std::sync::Arc;

use eventsourcing::{Codec, Event, EventStore, InMemoryEventStore, MessageMapping};
use outbox::{InMemoryOutbox, Outbox};
use snapshots::Snapshots;
use transactions::Transactions;

use crate::{Context, Unprepared};

#[cfg(feature = "postgres")]
use eventsourcing::PostgresEventStore;
#[cfg(feature = "sqlite")]
use eventsourcing::SqliteEventStore;
#[cfg(feature = "postgres")]
use outbox::PostgresOutbox;
#[cfg(feature = "sqlite")]
use outbox::SqliteOutbox;
#[cfg(feature = "postgres")]
use transactions::PostgresTransactions;
#[cfg(feature = "sqlite")]
use transactions::SqliteTransactions;

pub struct EventSourced<E> {
    pub events: Arc<dyn EventStore<E>>,
    pub transactions: Arc<dyn Transactions>,
    pub outbox: Arc<dyn Outbox>,
}

impl<E> EventSourced<E>
where
    E: Event + Clone + Send + Sync + 'static,
{
    /// Events of `feature` kept in memory.
    /// With `snapshots`, they are written in transactions the snapshots hand out,
    /// and join them as `<feature>/events`, each written through `codec`.
    /// The outbox joins as `<feature>/outbox`.
    pub fn in_memory(
        feature: &'static str,
        codec: Codec<E>,
        message_for: MessageMapping<E>,
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Self, Unprepared> {
        let outbox = Arc::new(InMemoryOutbox::new(
            context.messaging.publisher.clone(),
            context.clock.clone(),
        ));
        let events = InMemoryEventStore::enqueuing_to(outbox.clone(), message_for);
        ::snapshots::join(
            snapshots,
            &format!("{feature}/events"),
            Arc::new(events.snapshotted(codec)),
        )?;
        ::snapshots::join(snapshots, &format!("{feature}/outbox"), outbox.clone())?;

        Ok(Self {
            events: Arc::new(events),
            transactions: Arc::new(::snapshots::transactions(snapshots)),
            outbox,
        })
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
