use std::sync::Arc;

use assembly::{Adapters, Carried, Carrier, Needed};
use async_trait::async_trait;
use chores::{Chore, ChoreLeases};
use clock::Clock;
use jetstream::{FillingAlarm, JetStream, NatsBroadcasting};
use messaging::{Broadcasting, Publisher};

use crate::{Consuming, NatsConsuming};

/// Where the features' messages travel, once connected.
#[derive(Clone)]
pub enum Messages {
    /// In the same place the work is kept, handed out by `messaging::DeliveryConsumer`.
    InTheDatabase,
    /// On a NATS JetStream stream, declared already.
    OverNats(Box<JetStream>),
}

impl Messages {
    /// The messages as the app is handed them, which never learns that NATS carries them.
    pub fn carried(&self) -> Carried {
        match self {
            Self::InTheDatabase => Carried::InTheDatabase,
            Self::OverNats(jetstream) => Carried::By(Arc::new(OverNats((**jetstream).clone()))),
        }
    }

    /// What the instance needs answering for its messages to travel: the stream, when they travel on NATS.
    pub fn needed(&self) -> Option<Arc<dyn Needed>> {
        match self {
            Self::InTheDatabase => None,
            Self::OverNats(jetstream) => Some(Arc::new(StreamNeeded((**jetstream).clone()))),
        }
    }

    /// How the app's listeners take their messages, from where they travel.
    /// On NATS, the listeners are those `app` registers, so `Consuming::ready` waits until after it.
    pub fn consuming(&self, adapters: &Adapters) -> Consuming {
        match self {
            Self::InTheDatabase => Consuming::FromTheDatabase(adapters.consuming()),
            Self::OverNats(jetstream) => Consuming::FromNats(Box::new(NatsConsuming {
                jetstream: jetstream.as_ref().clone(),
                registered: adapters.registered(),
                clock: adapters.clock(),
                consumers_for_each_listener: messaging::CONSUMERS_FOR_EACH_LISTENER,
                handled_at_once: messaging::HANDLED_AT_ONCE,
                ack_wait: jetstream::ACK_WAIT,
            })),
        }
    }
}

/// NATS carrying the messages: publishing on the stream, broadcasting to every instance on it,
/// and the chore that watches how full the stream is.
struct OverNats(JetStream);

impl Carrier for OverNats {
    fn publisher(&self) -> Arc<dyn Publisher> {
        Arc::new(self.0.publisher())
    }

    fn broadcasting(&self) -> Arc<dyn Broadcasting> {
        Arc::new(NatsBroadcasting::new(&self.0))
    }

    fn chores(&self, leases: Arc<dyn ChoreLeases>, clock: Arc<dyn Clock>) -> Vec<Arc<dyn Chore>> {
        vec![Arc::new(FillingAlarm::new(self.0.clone(), leases, clock))]
    }
}

/// The stream the messages travel on, which answers while the NATS server is reached and holds it.
struct StreamNeeded(JetStream);

#[async_trait]
impl Needed for StreamNeeded {
    fn named(&self) -> &'static str {
        "the stream of messages"
    }

    async fn answers(&self) -> Result<(), String> {
        self.0.answers().await.map_err(|why| why.to_string())
    }
}
