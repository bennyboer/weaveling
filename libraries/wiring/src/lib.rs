mod event_sourced;
mod feature;
mod unprepared;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use event_sourced::EventSourced;
pub use feature::{Assembled, Feature, Storage, assemble, ports};
pub use unprepared::Unprepared;

#[cfg(feature = "postgres")]
pub use postgres::{Databases, ServerDatabases};

use std::sync::Arc;

use admitting::Routes;
use async_trait::async_trait;
use axum::Router;
use chores::Chore;
use clock::Clock;
use live::Topic;
use messaging::{Listener, Publisher};

pub struct Context {
    pub clock: Arc<dyn Clock>,
    pub publisher: Arc<dyn Publisher>,
    /// Whether there are accounts.
    /// If there are, a feature decides who may do what from the access updates it received itself.
    /// If there are none, it allows everyone.
    pub with_accounts: bool,
}

#[async_trait]
pub trait Settling: Send + Sync {
    async fn settle(&self);
}

pub struct Wired {
    /// The feature's routes, each admitting whom it says.
    pub admitting: Routes,
    // TODO G5c: `routes`, `guest_routes` and `open_routes` gone once every feature builds `Routes`,
    // and `admitting` renamed `routes` again, here and in `Assembled`, as `Wired::admitting` `Wired::serving`.
    pub routes: Router,
    /// The routes a guest signed in may call too, beside an account signed in.
    pub guest_routes: Router,
    pub open_routes: Router,
    pub topics: Vec<Arc<dyn Topic>>,
    pub listeners: Vec<Arc<dyn Listener>>,
    pub settling: Vec<Arc<dyn Settling>>,
    pub chores: Vec<Arc<dyn Chore>>,
}

impl Wired {
    /// A feature serving its routes, each admitting whom it says.
    pub fn admitting(routes: Routes) -> Self {
        Self {
            admitting: routes,
            ..Self::serving(Router::new())
        }
    }

    pub fn serving(routes: Router) -> Self {
        Self {
            admitting: Routes::new(),
            routes,
            guest_routes: Router::new(),
            open_routes: Router::new(),
            topics: Vec::new(),
            listeners: Vec::new(),
            settling: Vec::new(),
            chores: Vec::new(),
        }
    }

    pub fn serving_guests_too(mut self, guest_routes: Router) -> Self {
        self.guest_routes = guest_routes;
        self
    }

    pub fn serving_anyone(mut self, open_routes: Router) -> Self {
        self.open_routes = open_routes;
        self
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
