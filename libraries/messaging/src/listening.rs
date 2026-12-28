use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::time::Duration;

use async_trait::async_trait;
use thiserror::Error;

use crate::concurrency_limit::ConcurrencyLimit;
use crate::limiting_time::HANDLING_TIME_LIMIT;
use crate::message::Message;
use crate::routing::{RoutingKey, Subscription};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ListenerName(String);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InvalidListenerName {
    #[error("a listener must be named")]
    Empty,
    #[error("a listener name may hold only lowercase letters, digits and hyphens")]
    Malformed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Delivery {
    Kept,
    Fleeting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WithoutInbox {
    Sweep,
    Fleeting,
}

#[derive(Debug, Error)]
#[error("{listener} could not take in {routing}")]
pub struct NotHandled {
    pub listener: ListenerName,
    pub routing: RoutingKey,
    #[source]
    pub because: Box<dyn Error + Send + Sync>,
}

#[derive(Debug, Error)]
#[error("{routing} could not be handed over")]
pub struct Undelivered {
    pub routing: RoutingKey,
    #[source]
    pub because: Box<dyn Error + Send + Sync>,
}

#[async_trait]
pub trait Listener: Send + Sync {
    fn named(&self) -> ListenerName;

    fn listens_to(&self) -> Vec<Subscription>;

    fn hears(&self, routing: &RoutingKey) -> bool {
        self.listens_to().iter().any(|to| to.covers(routing))
    }

    fn delivery(&self) -> Delivery {
        Delivery::Kept
    }

    /// Whether the listener holds a connection to its feature's store for as long as it handles a message.
    /// Only such a listener is held to its feature's concurrency limit.
    /// One that only reads or writes briefly around slower work, or never, says no.
    fn holds_a_connection_while_handling(&self) -> bool {
        true
    }

    /// The limit this listener's messages are handled under, shared with the other listeners of its feature.
    /// A consumer waits for room under it before it claims anything, so nothing it claimed waits.
    fn concurrency_limit(&self) -> Option<ConcurrencyLimit> {
        None
    }

    /// How long this listener may take to handle a message, or messages that waited together.
    /// Past it the handling is given up, and the messages are refused to be offered again later.
    fn time_limit(&self) -> Duration {
        HANDLING_TIME_LIMIT
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled>;

    /// Handles messages that waited together, in the order they came,
    /// and answers for each of them whether it was handled.
    /// Each is handled on its own, unless the listener takes them in together.
    async fn handle_all(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
        let mut answered = Vec::with_capacity(messages.len());
        for message in messages {
            answered.push(self.handle(message).await);
        }

        answered
    }
}

pub type Failure = Box<dyn Error + Send + Sync>;

#[async_trait]
pub trait Handler: Send + Sync {
    const NAME: &'static str;
    const LISTENS_TO: &'static [&'static str];
    const WITHOUT_INBOX: WithoutInbox;

    async fn take_in(&self, message: &Message) -> Result<(), Failure>;
}

#[async_trait]
impl<H: Handler> Listener for H {
    fn named(&self) -> ListenerName {
        ListenerName::parse(H::NAME).expect("a handler's name is written at compile time")
    }

    fn listens_to(&self) -> Vec<Subscription> {
        H::LISTENS_TO
            .iter()
            .map(|pattern| {
                Subscription::parse(pattern)
                    .expect("a handler's patterns are written at compile time")
            })
            .collect()
    }

    fn delivery(&self) -> Delivery {
        match H::WITHOUT_INBOX {
            WithoutInbox::Sweep => Delivery::Kept,
            WithoutInbox::Fleeting => Delivery::Fleeting,
        }
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        self.take_in(message).await.map_err(|because| NotHandled {
            listener: self.named(),
            routing: message.routing.clone(),
            because,
        })
    }
}

/// Where a batch stopped: the messages before `at` were handed over, the one at `at` was refused.
#[derive(Debug, Error)]
#[error("the batch stopped at its message {at}")]
pub struct StoppedAt {
    pub at: usize,
    #[source]
    pub why: Undelivered,
}

#[async_trait]
pub trait Publisher: Send + Sync {
    async fn publish(&self, message: Message) -> Result<(), Undelivered>;

    /// Hands the messages over in order and stops at the first one refused.
    /// A publisher that can take them all at once does, so a batch costs one write.
    async fn publish_all(&self, messages: Vec<Message>) -> Result<(), StoppedAt> {
        for (at, message) in messages.into_iter().enumerate() {
            self.publish(message)
                .await
                .map_err(|why| StoppedAt { at, why })?;
        }

        Ok(())
    }
}

impl ListenerName {
    pub fn parse(name: &str) -> Result<Self, InvalidListenerName> {
        if name.is_empty() {
            return Err(InvalidListenerName::Empty);
        }

        if !name.chars().all(speakable) {
            return Err(InvalidListenerName::Malformed);
        }

        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn speakable(character: char) -> bool {
    character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
}

impl Display for ListenerName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl NotHandled {
    pub fn because(
        listener: ListenerName,
        routing: RoutingKey,
        reason: impl Error + Send + Sync + 'static,
    ) -> Self {
        Self {
            listener,
            routing,
            because: Box::new(reason),
        }
    }
}

impl Undelivered {
    pub fn because(routing: RoutingKey, reason: impl Error + Send + Sync + 'static) -> Self {
        Self {
            routing,
            because: Box::new(reason),
        }
    }
}

#[async_trait::async_trait]
pub trait Notifications: Send {
    async fn wait(&mut self);
}

/// Whom a wake-up from the deliveries is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Woken {
    /// A delivery waits for this listener.
    For(ListenerName),
    /// A delivery may wait for any listener, as when a refusal is tried again or wake-ups were missed.
    Everyone,
}

/// Tells, one after another, for whom deliveries came to wait.
#[async_trait::async_trait]
pub trait Wakes: Send {
    async fn woken(&mut self) -> Woken;
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::OffsetDateTime;

    use super::*;

    #[test]
    fn a_name_reads_back_as_it_was_written() {
        // when: a name is parsed
        let name = ListenerName::parse("ideas-catalog").expect("a plain name is fine");

        // then: it reads back as it was written
        assert_eq!(name.as_str(), "ideas-catalog");
        assert_eq!(name.to_string(), "ideas-catalog");
    }

    #[test]
    fn a_nameless_listener_is_refused() {
        // expect: an empty name is refused
        assert_eq!(ListenerName::parse(""), Err(InvalidListenerName::Empty));
    }

    #[test]
    fn a_name_that_would_not_survive_a_queue_is_refused() {
        // expect: a name with capitals, spaces, dots or underscores is refused
        for unspeakable in ["Ideas", "ideas catalog", "ideas.catalog", "ideas_catalog"] {
            assert_eq!(
                ListenerName::parse(unspeakable),
                Err(InvalidListenerName::Malformed),
                "{unspeakable} should not become a queue name"
            );
        }
    }

    #[test]
    fn digits_and_hyphens_are_welcome() {
        // expect: a name of lower case, digits and hyphens is taken
        assert!(ListenerName::parse("board-live-v2").is_ok());
    }

    struct Refusing;

    #[derive(Debug, Error)]
    #[error("the loom is jammed")]
    struct Jammed;

    #[async_trait]
    impl Handler for Refusing {
        const NAME: &'static str = "refuse-everything";
        const LISTENS_TO: &'static [&'static str] = &["idea.#", "project.deleted"];
        const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

        async fn take_in(&self, _message: &Message) -> Result<(), Failure> {
            Err(Box::new(Jammed))
        }
    }

    struct Glancing;

    #[async_trait]
    impl Handler for Glancing {
        const NAME: &'static str = "glance-at-everything";
        const LISTENS_TO: &'static [&'static str] = &["#"];
        const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Fleeting;

        async fn take_in(&self, _message: &Message) -> Result<(), Failure> {
            Ok(())
        }
    }

    #[test]
    fn a_sweep_is_kept_and_a_fleeting_handler_fleeting() {
        // given: a sweeping handler and a fleeting one
        let sweep: &dyn Listener = &Refusing;
        let glance: &dyn Listener = &Glancing;

        // then: the sweeping one is kept and the other fleeting
        assert_eq!(
            (sweep.delivery(), glance.delivery()),
            (Delivery::Kept, Delivery::Fleeting),
            "a handler without an inbox says why, and what it says is how it is delivered"
        );
    }

    #[test]
    fn a_handler_listens_as_it_declares() {
        // given: a handler
        let listener: &dyn Listener = &Refusing;

        // then: it is named, listens and is delivered as it declares
        assert_eq!(listener.named().as_str(), "refuse-everything");
        assert!(listener.hears(&RoutingKey::parse("idea.captured").expect("a plain key")));
        assert!(listener.hears(&RoutingKey::parse("project.deleted").expect("a plain key")));
        assert!(!listener.hears(&RoutingKey::parse("project.started").expect("a plain key")));
        assert_eq!(listener.delivery(), Delivery::Kept);
    }

    #[tokio::test]
    async fn a_handler_that_fails_says_who_failed_at_what_and_why() {
        // given: a message
        let routing = RoutingKey::parse("idea.captured").expect("a plain key");
        let message = Message::opening(routing.clone(), json!({}), OffsetDateTime::UNIX_EPOCH);

        // when: a handler fails at it
        let refused = Refusing
            .handle(&message)
            .await
            .expect_err("the handler refuses everything");

        // then: the refusal names the handler, the message's key and why
        assert_eq!(refused.listener.as_str(), "refuse-everything");
        assert_eq!(refused.routing, routing);
        assert_eq!(refused.because.to_string(), "the loom is jammed");
    }
}
