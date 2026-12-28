mod memory;
mod outbox;
mod relaying;

#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use memory::InMemoryOutbox;
pub use outbox::{Backlog, CLAIM_FOR, Delivered, KEPT_FOR, Origin, Outbox, OutboxError};
pub use relaying::{
    Cadence, OUTBOX_LOST, OUTBOX_OLDEST_WAITING_SECONDS, OUTBOX_WAITING, RelayTask,
};

#[cfg(feature = "postgres")]
pub use postgres::PostgresOutbox;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteOutbox;
