use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use messaging::{
    ConcurrencyLimit, Delivery, Listener, ListenerName, Message, NotHandled, Subscription,
};
use thiserror::Error;

use crate::Setting;

pub const WEAVELING_FLAKY: &str = "WEAVELING_FLAKY";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flakiness(f64);

#[derive(Debug, Error)]
#[error("{setting}; set it to the share of messages refused on purpose, from 0 to 1")]
pub struct Unflaky {
    pub setting: Setting,
}

#[derive(Debug, Error)]
#[error("refused on purpose, because {WEAVELING_FLAKY} is set")]
struct OnPurpose;

pub struct FlakyListener {
    listener: Arc<dyn Listener>,
    flakiness: Flakiness,
}

impl Flakiness {
    pub fn parse(setting: Setting) -> Result<Self, Unflaky> {
        match setting
            .value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|share| (0.0..=1.0).contains(share))
        {
            Some(share) => Ok(Self(share)),
            None => Err(Unflaky { setting }),
        }
    }

    fn strikes(self) -> bool {
        let roll = RandomState::new().build_hasher().finish() as f64 / u64::MAX as f64;

        roll < self.0
    }
}

impl FlakyListener {
    pub fn wrapping(listener: Arc<dyn Listener>, flakiness: Flakiness) -> Arc<dyn Listener> {
        Arc::new(Self {
            listener,
            flakiness,
        })
    }
}

#[async_trait]
impl Listener for FlakyListener {
    fn named(&self) -> ListenerName {
        self.listener.named()
    }

    fn listens_to(&self) -> Vec<Subscription> {
        self.listener.listens_to()
    }

    fn delivery(&self) -> Delivery {
        self.listener.delivery()
    }

    fn holds_a_connection_while_handling(&self) -> bool {
        self.listener.holds_a_connection_while_handling()
    }

    fn concurrency_limit(&self) -> Option<ConcurrencyLimit> {
        self.listener.concurrency_limit()
    }

    fn time_limit(&self) -> Duration {
        self.listener.time_limit()
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        if self.flakiness.strikes() {
            return Err(NotHandled::because(
                self.named(),
                message.routing.clone(),
                OnPurpose,
            ));
        }

        self.listener.handle(message).await
    }
}
