use std::collections::HashSet;

use async_trait::async_trait;
use thiserror::Error;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::listening::{ListenerName, Wakes};
use crate::message::Message;

pub const ATTEMPTS: i32 = 5;

pub const CLAIM_FOR: Duration = Duration::seconds(30);

pub const BACKOFF: Duration = Duration::milliseconds(200);

pub const SLOWER_BY: i32 = 5;

/// How long after it happened a refused message may still be tried again.
pub const RETRIABLE_FOR: Duration = Duration::days(30);

#[derive(Debug, Error)]
pub enum DeliveryError {
    #[error("the deliveries could not be reached: {0}")]
    Unreachable(String),
    #[error("delivery {delivery} holds something that is not a message: {why}")]
    Unreadable { delivery: i64, why: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Claim(Uuid);

impl Claim {
    pub fn drawn() -> Self {
        Self(Uuid::now_v7())
    }

    pub fn of(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
    pub id: i64,
    pub claim: Claim,
    pub listener: ListenerName,
    pub message: Message,
    pub attempts: i32,
}

/// The listeners a batch of deliveries waits for, each once.
pub(crate) fn waiting_listeners(deliveries: &[(ListenerName, Message)]) -> HashSet<&ListenerName> {
    deliveries.iter().map(|(listener, _)| listener).collect()
}

/// Personal data: whatever the features put in the messages they publish.
/// `deliveries` keeps each message until its listener handled it or gave up on it.
/// Kept so that each listener gets each message, even after a failure.
/// Cleaned up: a delivery is deleted once its listener handled it or gave up on it.
#[async_trait]
pub trait Deliveries: Send + Sync {
    async fn enqueue(
        &self,
        listener: &ListenerName,
        message: &Message,
    ) -> Result<(), DeliveryError>;

    /// Enqueues each message for its listener, in the order given.
    /// A store that can write them in one transaction does, so they are kept all or none.
    async fn enqueue_all(
        &self,
        deliveries: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        for (listener, message) in deliveries {
            self.enqueue(listener, message).await?;
        }

        Ok(())
    }

    /// Claims the deliveries due for one listener, the oldest first, at most `at_most` of them.
    async fn claim_due(
        &self,
        listener: &ListenerName,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<Vec<Queued>, DeliveryError>;

    async fn mark_as_handled(&self, queued: &Queued) -> Result<(), DeliveryError>;

    async fn mark_as_refused(
        &self,
        queued: &Queued,
        why: &str,
        again_at: OffsetDateTime,
    ) -> Result<(), DeliveryError>;

    /// Takes the delivery away for good and, in the same go, enqueues what announces it,
    /// so the announcement goes out exactly when the delivery is gone.
    /// A delivery no longer held by this claim is left alone, and nothing is announced.
    async fn give_up(
        &self,
        queued: &Queued,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError>;

    async fn waiting(&self) -> Result<usize, DeliveryError>;

    /// Wake-ups for whoever consumes, one for each delivery enqueued, saying for which listener.
    async fn wakes(&self) -> Result<Box<dyn Wakes>, DeliveryError>;
}

pub fn again_after(attempts: i32) -> Duration {
    BACKOFF * SLOWER_BY.pow((attempts.max(1) - 1).min(ATTEMPTS - 1) as u32)
}
