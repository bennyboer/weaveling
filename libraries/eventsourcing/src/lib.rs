mod agent;
mod aggregate;
mod codec;
mod context;
mod event;
mod forgetting;
mod memory;
mod message_mapping;
mod metadata;
mod patch;
#[cfg(any(test, feature = "testing"))]
mod refusing;
mod service;
mod store;
mod version;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

mod stored_agent;

#[cfg(test)]
mod testing;

#[cfg(any(test, feature = "testing"))]
pub use agent::an_author;
pub use agent::{AccountId, Agent, GuestId};
pub use aggregate::{Aggregate, AggregateId, AggregateType};
pub use codec::Codec;
pub use context::AggregateContext;
pub use event::{Event, EventName, Recorded};
pub use forgetting::{ENDED_EACH_BATCH, ENDED_KEPT_FOR, ForgetEndedStreams};
pub use memory::{InMemoryEventStore, SnapshottedEvents};
pub use message_mapping::MessageMapping;
pub use metadata::EventMetadata;
pub use patch::{Patch, Patcher};
#[cfg(any(test, feature = "testing"))]
pub use refusing::{FailsAppending, RefusesAppending};
pub use service::{Appended, EventSourcingService, ServiceError, Standing, tries_for};
pub use store::{EventStore, StoreError};
pub use version::Version;

#[cfg(feature = "postgres")]
pub use postgres::PostgresEventStore;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteEventStore;
