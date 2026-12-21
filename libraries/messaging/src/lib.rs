mod concurrency_limit;
mod consuming;
mod deliveries;
mod delivering;
mod fake;
mod giving_up;
mod in_process;
mod listening;
mod message;
mod redelivery;
#[cfg(test)]
mod redelivery_tests;
mod routing;

#[cfg(feature = "postgres")]
mod notifying;
#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use concurrency_limit::{ConcurrencyLimit, LISTENERS_SHARE_OF_POOL};
pub use consuming::{CONSUMERS_FOR_EACH_LISTENER, DeliveryConsumer, HANDLED_AT_ONCE};
pub use deliveries::InMemoryDeliveries;
pub use delivering::{
    ATTEMPTS, BACKOFF, CLAIM_FOR, Claim, DeadLetter, DeadLetterFilter, DeadLettersFound,
    DeadLettersSummary, Deliveries, DeliveryError, Queued, RETRIABLE_FOR, again_after,
    retriable_since,
};
pub use fake::FakePublisher;
pub use giving_up::{GIVEN_UP, GaveUp, Unannounced};
pub use in_process::InProcessDispatcher;
pub use listening::{
    Delivery, Failure, Handler, InvalidListenerName, Listener, ListenerName, NotHandled,
    Notifications, Publisher, StoppedAt, Undelivered, Wakes, WithoutInbox, Woken,
};
pub use message::{Conversation, Message, MessageId, Misshapen, Unshaped};
pub use redelivery::{REDELIVER, Unredeliverable};
pub use routing::{InvalidRoutingKey, RoutingKey, Subscription};

#[cfg(feature = "postgres")]
pub use deliveries::PostgresDeliveries;
#[cfg(feature = "postgres")]
pub use notifying::{Listening, listening_to};

#[cfg(feature = "sqlite")]
pub use deliveries::SqliteDeliveries;
