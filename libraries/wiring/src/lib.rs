mod event_sourced;
mod feature;
mod heard;
mod unprepared;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

#[cfg(test)]
mod context_tests;

pub use event_sourced::EventSourced;
pub use feature::{Assembled, Feature, Storage, assemble, assemble_adjusted, ports};
pub use heard::Heard;
pub use snapshots;
pub use snapshots::Snapshots;
pub use unprepared::Unprepared;

#[cfg(feature = "postgres")]
pub use postgres::{Databases, ServerDatabases};

use std::sync::Arc;

use admitting::Routes;
use async_trait::async_trait;
use authorizing::AccessChanges;
use chores::Chore;
use clock::Clock;
use email::AddressKey;
use live::{Broadcaster, Channel, Teller, Topic};
use messaging::{Broadcasting, InProcessBroadcasting, Listener, Publisher};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub struct Context {
    pub clock: Arc<dyn Clock>,
    pub messaging: Messaging,
    /// Whether there are accounts.
    /// If there are, a feature decides who may do what from the access updates it received itself.
    /// If there are none, it allows everyone.
    pub with_accounts: bool,
    /// What the instance keeps secret, the same for every feature.
    pub secrets: Secrets,
}

/// What carries what a feature says beyond itself.
#[derive(Clone)]
pub struct Messaging {
    /// Hands the feature's messages to the listeners, each taken in by one instance.
    pub publisher: Arc<dyn Publisher>,
    /// Carries what one instance tells to every instance: what the tellers tell and whose access changed.
    pub broadcasting: Arc<dyn Broadcasting>,
}

impl Messaging {
    /// Messages handed to `publisher`, and what is told broadcast within this process alone.
    pub fn in_process(publisher: Arc<dyn Publisher>) -> Self {
        Self {
            publisher,
            broadcasting: Arc::new(InProcessBroadcasting::new()),
        }
    }
}

impl Context {
    /// A teller whose frames reach the sockets following it on every instance, broadcast on `topic`.
    pub async fn teller<C>(
        &self,
        broadcaster: Broadcaster<C>,
        topic: messaging::Topic,
    ) -> Result<Teller<C>, Unprepared>
    where
        C: Channel + Serialize + DeserializeOwned,
    {
        Ok(Teller::broadcast_over(broadcaster, self.messaging.broadcasting.clone(), topic).await?)
    }

    /// The changes to who may do what in `feature`, told to its watches on every instance.
    pub async fn access_changes_of(
        &self,
        feature: &'static str,
    ) -> Result<AccessChanges, Unprepared> {
        Ok(AccessChanges::broadcast_over(
            self.messaging.broadcasting.clone(),
            messaging::Topic::named("access").of(feature),
        )
        .await?)
    }
}

/// What the instance keeps secret, the same for every feature.
#[derive(Debug, Clone)]
pub struct Secrets {
    /// The key for addresses, so every feature draws the same digest of an address.
    pub address_key: AddressKey,
}

impl Secrets {
    /// Secrets drawn anew, kept only for as long as the instance runs.
    pub fn drawn() -> Self {
        Self {
            address_key: AddressKey::drawn(),
        }
    }
}

#[async_trait]
pub trait Settling: Send + Sync {
    async fn settle(&self);
}

pub struct Wired {
    /// The feature's routes, each admitting whom it says.
    pub routes: Routes,
    pub topics: Vec<Arc<dyn Topic>>,
    pub listeners: Vec<Arc<dyn Listener>>,
    pub settling: Vec<Arc<dyn Settling>>,
    pub chores: Vec<Arc<dyn Chore>>,
}

impl Wired {
    /// A feature serving its routes, each admitting whom it says.
    pub fn serving(routes: Routes) -> Self {
        Self {
            routes,
            topics: Vec::new(),
            listeners: Vec::new(),
            settling: Vec::new(),
            chores: Vec::new(),
        }
    }

    pub fn followed_live(mut self, topics: Vec<Arc<dyn Topic>>) -> Self {
        self.topics = topics;
        self
    }

    pub fn listening(mut self, listeners: Vec<Arc<dyn Listener>>) -> Self {
        self.listeners = listeners;
        self
    }

    pub fn settling_before_stopping(mut self, settling: Vec<Arc<dyn Settling>>) -> Self {
        self.settling = settling;
        self
    }

    pub fn doing_chores(mut self, chores: Vec<Arc<dyn Chore>>) -> Self {
        self.chores = chores;
        self
    }
}
