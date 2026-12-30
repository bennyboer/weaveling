use std::sync::Arc;

use access::{AccessAuthorizer, InMemoryAccess, KnownAccess};
use admission::Routes;
use chores::{Chore, InMemoryChoreLeases};
use clock::Clock;
use eventsourcing::InMemoryEventStore;
use ideas_catalog::InMemoryIdeaCatalog;
use ideas_core::{IdeaEvent, IdeasCore};
use inbox::InMemoryInbox;
use messaging::{DeliveryConsumer, InMemoryDeliveries, InProcessDispatcher, Listener};
use outbox::{InMemoryOutbox, Outbox};
use rebuilds_support::InMemoryRebuildRuns;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use trash_keeping::InMemoryTrash;
use wiring::{Context, Heard, Messaging, Secrets};

const CATALOGUING: &str = "catalogue-idea";
const PURGING: &str = "purge-the-ideas-trash";
const REBUILDING: &str = "rebuild-idea-lists";

pub struct Wired {
    pub ideas: IdeasCore,
    pub routes: Routes,
    pub store: Arc<InMemoryEventStore<IdeaEvent>>,
    pub outbox: Arc<InMemoryOutbox>,
    pub consuming: DeliveryConsumer,
    pub catalog: Arc<InMemoryIdeaCatalog>,
    pub trash: Arc<InMemoryTrash>,
    pub purging: Arc<dyn Chore>,
    pub rebuilds: Arc<InMemoryRebuildRuns>,
    pub rebuilding: Arc<dyn Chore>,
    pub projector: Arc<dyn Listener>,
}

/// Ideas without accounts, where everyone may do everything in the projects the tests work in, as they were started.
pub fn a_workbench(clock: Arc<dyn Clock>) -> Wired {
    a_workbench_keeping(
        clock,
        Arc::new(InMemoryAccess::having_heard_of(STARTED)),
        false,
    )
}

/// The projects the tests work in, heard of as started.
pub const STARTED: &[&str] = &["project_1", "project_2", "project_loom"];

/// Ideas with accounts, where who may do what is stored in the ideas' own access records.
pub fn a_workbench_with_accounts(clock: Arc<dyn Clock>) -> Wired {
    a_workbench_keeping(clock, Arc::new(InMemoryAccess::new()), true)
}

pub fn a_workbench_keeping(
    clock: Arc<dyn Clock>,
    access: Arc<dyn KnownAccess>,
    with_accounts: bool,
) -> Wired {
    let deliveries = Arc::new(InMemoryDeliveries::new());
    let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
    let outbox = Arc::new(InMemoryOutbox::new(dispatcher.clone(), clock.clone()));
    let store = Arc::new(InMemoryEventStore::enqueuing_to(
        outbox.clone(),
        ideas_messaging::message_for,
    ));
    let tombstones = InMemoryTombstones::new();
    let catalog = Arc::new(InMemoryIdeaCatalog::new(tombstones.clone()));
    let trash = Arc::new(InMemoryTrash::new());
    let rebuilds = Arc::new(InMemoryRebuildRuns::new());
    let ports = ideas_wiring::Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        events: store.clone(),
        transactions: Arc::new(InMemoryTransactions::new()),
        catalog: catalog.clone(),
        tombstones: Arc::new(tombstones.clone()),
        trash: trash.clone(),
        projects: Arc::new(projects_support::InMemoryKnownProjects::new(tombstones)),
        heard: Heard {
            access: AccessAuthorizer::new(access),
            inbox: Arc::new(InMemoryInbox::new(clock.clone())),
        },
        outbox: outbox.clone(),
        rebuilds: rebuilds.clone(),
    };
    let context = Context {
        with_accounts,
        clock,
        messaging: Messaging::in_process(dispatcher.clone()),
        secrets: Secrets::drawn(),
    };
    let wired = ideas_wiring::wire(&ports, &context);

    for listener in &wired.listeners {
        dispatcher.listen(listener.clone());
    }

    let projector = wired
        .listeners
        .iter()
        .find(|listener| listener.named().as_str() == CATALOGUING)
        .cloned()
        .expect("the feature should wire a catalog projector");
    let purging = wired
        .chores
        .iter()
        .find(|chore| chore.named() == PURGING)
        .cloned()
        .expect("the feature should wire the purge of its trash");
    let rebuilding = wired
        .chores
        .iter()
        .find(|chore| chore.named() == REBUILDING)
        .cloned()
        .expect("the feature should wire the rebuild of its lists");

    Wired {
        ideas: ideas_wiring::core(&ports, &context),
        routes: wired
            .routes
            .merge(live::live_socket(live::Topics::of(wired.topics))),
        store,
        outbox,
        consuming: DeliveryConsumer::new(dispatcher.clone(), deliveries, context.clock.clone()),
        catalog,
        trash,
        purging,
        rebuilds,
        rebuilding,
        projector,
    }
}

impl Wired {
    pub async fn settle(&self) {
        loop {
            let published = self
                .outbox
                .deliver(128)
                .await
                .expect("delivering should succeed")
                .published;
            let taken = self.consuming.drain(128).await;

            if published == 0 && taken == 0 {
                break;
            }
        }
    }
}
