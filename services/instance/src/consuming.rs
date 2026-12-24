use std::sync::Arc;
use std::time::Duration;

use clock::Clock;
use jetstream::{FleetingSubscriptions, JetStream, JetStreamConsumer, JetStreamError};
use messaging::{DeliveryConsumer, InProcessDispatcher};
use tokio::sync::watch;

/// How the listeners will take their messages, before they are ready to.
pub enum Consuming {
    FromTheDatabase(DeliveryConsumer),
    FromNats(Box<NatsConsuming>),
}

/// Taking the messages from NATS, once the listeners are registered.
pub struct NatsConsuming {
    pub(crate) jetstream: JetStream,
    pub(crate) registered: Arc<InProcessDispatcher>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) consumers_for_each_listener: usize,
    pub(crate) handled_at_once: usize,
    pub(crate) ack_wait: Duration,
}

/// The listeners' consumers, ready to run.
pub enum Consumers {
    FromTheDatabase(DeliveryConsumer),
    FromNats {
        kept: Box<JetStreamConsumer>,
        fleeting: FleetingSubscriptions,
    },
}

impl Consuming {
    /// How many consumers take each listener's messages at once, at least one.
    pub fn with_consumers_for_each_listener(self, consumers: usize) -> Self {
        match self {
            Self::FromTheDatabase(consumer) => {
                Self::FromTheDatabase(consumer.with_consumers_for_each_listener(consumers))
            }
            Self::FromNats(nats) => Self::FromNats(Box::new(NatsConsuming {
                consumers_for_each_listener: consumers.max(1),
                ..*nats
            })),
        }
    }

    /// How many messages all listeners together handle at once, at least one.
    pub fn handling_at_most_at_once(self, messages: usize) -> Self {
        match self {
            Self::FromTheDatabase(consumer) => {
                Self::FromTheDatabase(consumer.handling_at_most_at_once(messages))
            }
            Self::FromNats(nats) => Self::FromNats(Box::new(NatsConsuming {
                handled_at_once: messages.max(1),
                ..*nats
            })),
        }
    }

    /// How long NATS waits for a message handed out to be acked before it hands it out again.
    /// The database's deliveries keep their own wait.
    pub fn acking_within(self, ack_wait: Duration) -> Self {
        match self {
            Self::FromTheDatabase(consumer) => Self::FromTheDatabase(consumer),
            Self::FromNats(nats) => Self::FromNats(Box::new(NatsConsuming { ack_wait, ..*nats })),
        }
    }

    /// Ready to run, once `app` registered the listeners and before the relays start.
    /// On NATS it declares a durable consumer for each kept listener and subscribes each fleeting one,
    /// as the stream keeps only what some consumer hears. A consumer no listener is named after is removed.
    pub async fn ready(self) -> Result<Consumers, JetStreamError> {
        match self {
            Self::FromTheDatabase(consumer) => Ok(Consumers::FromTheDatabase(consumer)),
            Self::FromNats(nats) => {
                let listeners = nats.registered.listeners();
                let kept =
                    JetStreamConsumer::new(nats.jetstream.clone(), listeners.clone(), nats.clock)
                        .with_consumers_for_each_listener(nats.consumers_for_each_listener)
                        .handling_at_most_at_once(nats.handled_at_once)
                        .acking_within(nats.ack_wait);
                kept.declare().await?;
                let fleeting = FleetingSubscriptions::subscribe(&nats.jetstream, listeners).await?;

                Ok(Consumers::FromNats {
                    kept: Box::new(kept),
                    fleeting,
                })
            }
        }
    }
}

impl Consumers {
    /// Hands the listeners their messages until stopped, and settles what they hold before it returns.
    pub async fn run(self, stopped: watch::Receiver<bool>) {
        match self {
            Self::FromTheDatabase(consumer) => consumer.run(stopped).await,
            Self::FromNats { kept, fleeting } => {
                tokio::join!((*kept).run(stopped.clone()), fleeting.run(stopped));
            }
        }
    }
}
