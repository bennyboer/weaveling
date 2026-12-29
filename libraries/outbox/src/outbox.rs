use async_trait::async_trait;
use messaging::{Message, Notifications};
use serde::Serialize;
use thiserror::Error;
use time::{Duration, OffsetDateTime};
use transactions::{Failure, Transaction};

#[derive(Debug, Clone, Copy)]
pub struct Origin<'a> {
    pub aggregate: &'a str,
    pub kind: &'a str,
    pub version: Option<u64>,
}

impl<'a> Origin<'a> {
    pub fn unversioned(aggregate: &'a str, kind: &'a str) -> Self {
        Self {
            aggregate,
            kind,
            version: None,
        }
    }
}

pub use messaging::CLAIM_FOR;

pub const KEPT_FOR: Duration = Duration::days(90);

#[derive(Debug, Error)]
pub enum OutboxError {
    #[error("the outbox could not be reached: {0}")]
    Unreachable(String),
    #[error("outbox entry {entry} holds something that is not a message: {why}")]
    Unreadable { entry: i64, why: String },
    #[error(transparent)]
    Transacting(#[from] Failure),
}

impl OutboxError {
    /// The outbox could not be reached, for the reason given.
    pub fn unreachable(failure: impl std::fmt::Display) -> Self {
        Self::Unreachable(failure.to_string())
    }
}

/// What an outbox still holds that was never published: how many messages, and when the oldest of them happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backlog {
    pub entries: u64,
    pub oldest_happened_at: Option<OffsetDateTime>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Delivered {
    pub published: usize,
    pub refused: usize,
}

/// Personal data: whatever the features put in the messages they publish.
/// This can be a name, an address or what someone wrote.
/// Kept until the message is published.
/// After that it is kept for `KEPT_FOR` as a record of what was sent.
/// A state message, which carries the whole of something, is kept only until a newer one of the same thing
/// is enqueued: its receivers keep only the newest, so the older ones are worth nothing.
/// Cleaned up: the sweep of each `RelayTask` calls `delete_published`.
/// It deletes messages published longer ago than `KEPT_FOR`.
/// The same sweep calls `delete_never_published`.
/// It deletes a message still waiting that happened longer ago than `KEPT_FOR`, as it could never be published.
/// It logs an error when it does, since such a message is lost.
/// `EventStore::forget` deletes an aggregate's published messages sooner,
/// together with its stream, so no feature can forget one and keep the other.
/// `EventStore::forget_published` does the same for a stream that is kept.
#[async_trait]
pub trait Outbox: Send + Sync {
    /// Puts a message in inside the writer's transaction, so it goes out only if the transaction commits.
    /// Each backend writes this once: `postgres::enqueue`, `sqlite::enqueue` and `InMemoryOutbox::enqueue_after_commit`.
    /// A store that shares the outbox's database calls that directly instead of holding an outbox.
    async fn enqueue_within(
        &self,
        transaction: &mut Transaction,
        origin: Origin<'_>,
        message: &Message,
    ) -> Result<(), OutboxError>;

    async fn deliver(&self, at_most: i64) -> Result<Delivered, OutboxError>;

    async fn delete_published(
        &self,
        before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, OutboxError>;

    /// Deletes the messages still waiting that happened before the time given, the oldest first,
    /// at most `at_most` of them. Returns how many it deleted.
    async fn delete_never_published(
        &self,
        happened_before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, OutboxError>;

    /// How many messages wait to be published, and when the oldest of them happened.
    async fn backlog(&self) -> Result<Backlog, OutboxError>;

    async fn notifications(&self) -> Result<Box<dyn Notifications>, OutboxError>;
}

impl dyn Outbox {
    pub async fn enqueue_follow_up_within(
        &self,
        transaction: &mut Transaction,
        origin: Origin<'_>,
        heard: &Message,
        routing: &str,
        payload: &(impl Serialize + Sync),
        now: OffsetDateTime,
    ) -> Result<(), OutboxError> {
        self.enqueue_within(transaction, origin, &heard.follow_up(routing, payload, now))
            .await
    }
}
