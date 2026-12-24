use std::sync::Arc;

use chores::{Chore, ChoreLeases};
use clock::Clock;
use messaging::{Broadcasting, InProcessBroadcasting, Publisher};

/// Where the features' messages travel, as the app is handed them.
#[derive(Clone)]
pub enum Carried {
    /// In the same place the work is kept, handed out by `messaging::DeliveryConsumer`.
    InTheDatabase,
    /// By what the instance connected to, such as a NATS JetStream stream.
    By(Arc<dyn Carrier>),
}

/// What carries the features' messages, and the tellings and access changes, beyond the database.
/// The instance connects to it before the app is assembled, so the app never learns what it is.
pub trait Carrier: Send + Sync {
    fn publisher(&self) -> Arc<dyn Publisher>;

    /// What carries the tellings and access changes to every instance it reaches.
    fn broadcasting(&self) -> Arc<dyn Broadcasting>;

    /// The chores that look after it, run with the leases kept in the messaging's database.
    fn chores(&self, leases: Arc<dyn ChoreLeases>, clock: Arc<dyn Clock>) -> Vec<Arc<dyn Chore>>;
}

impl Carried {
    /// What carries the tellings and access changes:
    /// with the messages in the database only to this instance, otherwise as far as the carrier reaches.
    pub fn broadcasting(&self) -> Arc<dyn Broadcasting> {
        match self {
            Self::InTheDatabase => Arc::new(InProcessBroadcasting::new()),
            Self::By(carrier) => carrier.broadcasting(),
        }
    }
}
