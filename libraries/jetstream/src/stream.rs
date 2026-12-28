use std::time::Duration;

use async_nats::jetstream::stream::{Config, DiscardPolicy, RetentionPolicy, StorageType};
use async_nats::jetstream::{self, Context};
use messaging::{RETRIABLE_FOR, RoutingKey, Subscription};

use crate::subjects::Untranslatable;
use crate::{JetStreamError, JetStreamPublisher};

/// The root every subject of Weaveling's messages lies beneath, and the name of their stream, unless set otherwise.
pub const ROOT: &str = "weaveling";

/// How long the stream remembers a message's id, so the same message published again is stored once.
/// Well above a relay's lease, so a batch handed over again after a crash is still recognised.
pub const DEDUPLICATED_FOR: Duration = Duration::from_secs(60 * 60);

/// How many bytes the stream holds at most, unless set otherwise: 1 GiB.
/// That is millions of messages, far more than a backlog of hours.
pub const MAX_BYTES: u64 = 1 << 30;

/// Weaveling's messages on a NATS server with JetStream: one stream, named after the root,
/// over every subject beneath it.
/// Personal data: what the messages carry, such as names and addresses in their payloads.
/// Cleaned up: a message goes once every listener that hears it has taken it,
/// and none is kept longer than `messaging::RETRIABLE_FOR`.
/// The stream never holds more than its limit of bytes.
#[derive(Clone)]
pub struct JetStream {
    context: Context,
    /// The first part of every subject, `weaveling` in `weaveling.idea.captured`, and the name of the stream.
    root: String,
    max_bytes: u64,
}

impl JetStream {
    /// Connects to the NATS server at the address, for the stream named after the root.
    pub async fn connect(address: &str, root: &str) -> Result<Self, JetStreamError> {
        if root.is_empty() || !root.chars().all(nameable) {
            return Err(JetStreamError::Misnamed(root.to_owned()));
        }
        let client = async_nats::connect(address)
            .await
            .map_err(JetStreamError::unreachable)?;

        Ok(Self {
            context: jetstream::new(client),
            root: root.to_owned(),
            max_bytes: MAX_BYTES,
        })
    }

    /// How many bytes the stream holds at most. Once it is full, it refuses what is published.
    pub fn limited_to(mut self, max_bytes: u64) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// Declares the stream, or brings the one there up to date, so an empty server needs nothing done by hand.
    /// A message is kept until every listener that hears it has taken it.
    /// A full stream refuses what is published rather than dropping the oldest, so the outbox tries it again.
    pub async fn declare(&self) -> Result<(), JetStreamError> {
        self.context
            .create_or_update_stream(Config {
                name: self.root.clone(),
                subjects: vec![format!("{}.>", self.root)],
                retention: RetentionPolicy::Interest,
                discard: DiscardPolicy::New,
                max_bytes: i64::try_from(self.max_bytes).unwrap_or(i64::MAX),
                storage: StorageType::File,
                max_age: RETRIABLE_FOR.unsigned_abs(),
                duplicate_window: DEDUPLICATED_FOR,
                ..Config::default()
            })
            .await
            .map_err(JetStreamError::undeclared)?;

        Ok(())
    }

    /// Asks the server about the stream, which answers only while the server is reached and the stream is there.
    pub async fn answers(&self) -> Result<(), JetStreamError> {
        self.context
            .get_stream(&self.root)
            .await
            .map(drop)
            .map_err(JetStreamError::unreachable)
    }

    /// The publisher that hands messages over to the stream.
    pub fn publisher(&self) -> JetStreamPublisher {
        JetStreamPublisher::new(self.context.clone(), self.root.clone())
    }

    /// The name of the stream, which is the root.
    pub fn stream_name(&self) -> &str {
        &self.root
    }

    /// The subject a message is published on.
    pub fn subject_of(&self, routing: &RoutingKey) -> String {
        crate::subjects::of(&self.root, routing)
    }

    /// The subjects that hear what a subscription hears.
    pub fn subjects_heard_by(
        &self,
        subscription: &Subscription,
    ) -> Result<Vec<String>, Untranslatable> {
        crate::subjects::heard_by(&self.root, subscription)
    }

    /// The JetStream context, for what this library does not offer yet.
    pub fn context(&self) -> &Context {
        &self.context
    }
}

fn nameable(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '-' || character == '_'
}
