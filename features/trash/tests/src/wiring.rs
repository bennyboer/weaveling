use std::sync::Arc;

use access::{AccessAuthorizer, InMemoryAccess};
use admission::Routes;
use chores::InMemoryChoreLeases;
use clock::FixedClock;
use inbox::InMemoryInbox;
use messaging::{InMemoryDeliveries, InProcessDispatcher, Listener};
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};
use trash_catalog::InMemoryTrashList;
use wiring::{Context, Heard, Messaging, Secrets};

pub const PROJECT: &str = "project_1";

const LISTING: &str = "list-the-trash";

pub struct Wired {
    pub routes: Routes,
    pub list: Arc<InMemoryTrashList>,
    pub transactions: Arc<dyn Transactions>,
    pub listing: Arc<dyn Listener>,
    pub listeners: Vec<Arc<dyn Listener>>,
}

impl Wired {
    /// The listener wired under the name given.
    pub fn listener(&self, named: &str) -> Arc<dyn Listener> {
        self.listeners
            .iter()
            .find(|listener| listener.named().as_str() == named)
            .cloned()
            .expect("the feature should wire this listener")
    }
}

/// The trash with accounts, where who may read a project is what its access heard.
pub async fn a_workbench(access: InMemoryAccess) -> Wired {
    let clock = Arc::new(FixedClock::new(clock::at(1_700_000_000)));
    let tombstones = InMemoryTombstones::new();
    let list = Arc::new(InMemoryTrashList::new(tombstones.clone()));
    let transactions: Arc<dyn Transactions> = Arc::new(InMemoryTransactions::new());
    let ports = trash_wiring::Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        transactions: transactions.clone(),
        list: list.clone(),
        tombstones: Arc::new(tombstones),
        heard: Heard {
            access: AccessAuthorizer::new(Arc::new(access)),
            inbox: Arc::new(InMemoryInbox::new(clock.clone())),
        },
    };
    let context = Context {
        with_accounts: true,
        clock,
        messaging: Messaging::in_process(Arc::new(InProcessDispatcher::queueing_to(Arc::new(
            InMemoryDeliveries::new(),
        )))),
        secrets: Secrets::drawn(),
    };
    let wired = trash_wiring::wire(&ports, &context)
        .await
        .expect("the feature should be wired");
    let listing = wired
        .listeners
        .iter()
        .find(|listener| listener.named().as_str() == LISTING)
        .cloned()
        .expect("the feature should wire its listing");

    Wired {
        routes: wired.routes,
        list,
        transactions,
        listing,
        listeners: wired.listeners,
    }
}
