use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::pin::Pin;

use async_trait::async_trait;
use futures_util::{Stream, StreamExt};
use thiserror::Error;

/// The name of a topic, saying what it carries, such as `feedback-given`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Topic(&'static str);

impl Topic {
    /// A topic of the given name. Only lowercase letters, digits and hyphens make one.
    /// The name is written at compile time, so a malformed one is a mistake in the code and panics.
    pub fn named(name: &'static str) -> Self {
        assert!(
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "a topic's name holds only lowercase letters, digits and hyphens, not `{name}`"
        );

        Self(name)
    }

    pub fn as_str(&self) -> &'static str {
        self.0
    }
}

impl Display for Topic {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// What a topic could not be heard for.
#[derive(Debug, Error)]
#[error("the topic {topic} could not be heard")]
pub struct Unheard {
    pub topic: Topic,
    #[source]
    pub because: Box<dyn Error + Send + Sync>,
}

impl Unheard {
    pub fn because(topic: Topic, because: impl Error + Send + Sync + 'static) -> Self {
        Self {
            topic,
            because: Box::new(because),
        }
    }
}

/// What is broadcast on one topic, from when the hearing began.
pub struct Heard(Pin<Box<dyn Stream<Item = Vec<u8>> + Send>>);

impl Heard {
    pub fn from_stream(heard: impl Stream<Item = Vec<u8>> + Send + 'static) -> Self {
        Self(Box::pin(heard))
    }

    /// What is broadcast next, or none once nothing can be heard any more.
    pub async fn next(&mut self) -> Option<Vec<u8>> {
        self.0.next().await
    }
}

/// Carries what one instance tells to every instance, itself included.
#[async_trait]
pub trait Broadcasting: Send + Sync {
    /// Hands `told` to whoever hears `topic`, on every instance.
    /// It never waits. What cannot be handed over is lost.
    fn broadcast(&self, topic: Topic, told: Vec<u8>);

    /// What is broadcast on `topic` from now on, in the order each instance broadcast it.
    /// Once this returns, what is broadcast reaches it.
    async fn hear(&self, topic: Topic) -> Result<Heard, Unheard>;
}
