use std::sync::Arc;

use access::{AccessAuthorizer, InMemoryAccess, KnownAccess};
use accounts_support::InMemoryAccountPeople;
use admission::Routes;
use axum_test::TestServer;
use chores::{Chore, InMemoryChoreLeases};
use clock::Clock;
use eventsourcing::{Agent, InMemoryEventStore};
use guests_support::InMemoryGuestAccess;
use inbox::InMemoryInbox;
use limits::InMemoryThrottles;
use live::{Broadcaster, Topics};
use messaging::{DeliveryConsumer, InMemoryDeliveries, InProcessDispatcher, Listener, Message};
use outbox::{InMemoryOutbox, Outbox};
use readings_catalog::{InMemoryReadingCopyCatalog, InMemoryReadingCopyContents};
use readings_core::{AccountParts, KnownBooks, KnownSceneTexts, ReadingCopyEvent, ReadingsCore};
use rebuilds_support::InMemoryRebuildRuns;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use wiring::{Context, Heard, Messaging, Secrets};

use crate::sample::SampleBook;

const REBUILDING: &str = "rebuild-reading-lists";

/// The projects the tests work in, heard of as started.
pub const STARTED: &[&str] = &["project_1", "project_2", "project_loom"];

/// How the readings are set up: who may do what, and where their books come from.
pub struct Bench {
    pub clock: Arc<dyn Clock>,
    pub access: Arc<dyn KnownAccess>,
    pub with_accounts: bool,
    pub books: Arc<dyn KnownBooks>,
    pub scene_texts: Arc<dyn KnownSceneTexts>,
    pub tombstones: InMemoryTombstones,
}

impl Bench {
    /// The readings without accounts around the sample book,
    /// where everyone may do everything in the projects the tests work in, as they were started.
    pub fn sample(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            access: Arc::new(InMemoryAccess::having_heard_of(STARTED)),
            with_accounts: false,
            books: Arc::new(SampleBook),
            scene_texts: Arc::new(SampleBook),
            tombstones: InMemoryTombstones::new(),
        }
    }

    /// The readings wired as production wires them, on these ports.
    pub async fn wired(self) -> Wired {
        let deliveries = Arc::new(InMemoryDeliveries::new());
        let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
        let outbox = Arc::new(InMemoryOutbox::new(dispatcher.clone(), self.clock.clone()));
        let contents = Arc::new(InMemoryReadingCopyContents::new());
        let events = Arc::new(InMemoryEventStore::enqueuing_to(
            outbox.clone(),
            readings_messaging::message_for,
        ));
        let guest_access = Arc::new(InMemoryGuestAccess::new(self.tombstones.clone()));
        let reading_copy_catalog = Arc::new(InMemoryReadingCopyCatalog::new());
        let rebuilds = Arc::new(InMemoryRebuildRuns::new());
        let ports = readings_wiring::Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            books: self.books,
            scene_texts: self.scene_texts,
            copies: reading_copy_catalog.clone(),
            accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                self.tombstones.clone(),
            ))),
            guest_access: guest_access.clone(),
            reading_copy_contents: contents.clone(),
            events: events.clone(),
            tombstones: Arc::new(self.tombstones),
            transactions: Arc::new(InMemoryTransactions::new()),
            heard: Heard {
                access: AccessAuthorizer::new(self.access),
                inbox: Arc::new(InMemoryInbox::new(self.clock.clone())),
            },
            outbox: outbox.clone(),
            throttles: Arc::new(InMemoryThrottles::default()),
            making_reading_copies: readings_core::MAKING_READING_COPIES_ALLOWED,
            reading_copies_each_project: readings_core::READING_COPIES_PER_PROJECT.most(),
            rebuilds: rebuilds.clone(),
        };
        let context = Context {
            with_accounts: self.with_accounts,
            clock: self.clock,
            messaging: Messaging::in_process(dispatcher.clone()),
            secrets: Secrets::drawn(),
        };
        let broadcaster = Broadcaster::new();
        let wired = readings_wiring::wire_telling(&ports, &context, broadcaster.clone())
            .await
            .expect("the feature should be wired");

        for listener in &wired.listeners {
            dispatcher.listen(listener.clone());
        }
        let rebuilding = wired
            .chores
            .iter()
            .find(|chore| chore.named() == REBUILDING)
            .cloned()
            .expect("the feature should wire the rebuild of its lists");

        Wired {
            readings: readings_wiring::core(&ports, &context, live::Teller::new(broadcaster)),
            routes: wired
                .routes
                .merge(live::live_socket(Topics::of(wired.topics))),
            listeners: wired.listeners,
            contents,
            guest_access,
            reading_copy_catalog,
            rebuilds,
            rebuilding,
            events,
            outbox,
            consuming: DeliveryConsumer::new(dispatcher, deliveries, context.clock.clone()),
        }
    }
}

/// The readings without accounts around the sample book, as `Bench::sample` sets them up.
pub async fn a_workbench(clock: Arc<dyn Clock>) -> Wired {
    Bench::sample(clock).wired().await
}

/// The readings with accounts around the sample book, where nobody has been heard of yet.
pub async fn a_workbench_with_accounts(clock: Arc<dyn Clock>) -> Wired {
    Bench {
        access: Arc::new(InMemoryAccess::new()),
        with_accounts: true,
        ..Bench::sample(clock)
    }
    .wired()
    .await
}

pub struct Wired {
    pub readings: ReadingsCore,
    pub routes: Routes,
    pub listeners: Vec<Arc<dyn Listener>>,
    pub contents: Arc<InMemoryReadingCopyContents>,
    pub guest_access: Arc<InMemoryGuestAccess>,
    pub reading_copy_catalog: Arc<InMemoryReadingCopyCatalog>,
    pub rebuilds: Arc<InMemoryRebuildRuns>,
    pub rebuilding: Arc<dyn Chore>,
    pub events: Arc<InMemoryEventStore<ReadingCopyEvent>>,
    outbox: Arc<InMemoryOutbox>,
    consuming: DeliveryConsumer,
}

impl Wired {
    /// The readings' routes, as the agent asks them.
    pub fn served_as(&self, agent: Agent) -> TestServer {
        TestServer::new(self.routes.clone().served_as(agent))
    }

    /// The one socket, as the agent opens it.
    pub fn socket_as(&self, agent: Agent) -> TestServer {
        TestServer::builder()
            .http_transport()
            .build(self.routes.clone().served_as(agent))
    }

    /// The wired listener of that name.
    pub fn listener(&self, named: &str) -> &Arc<dyn Listener> {
        self.listeners
            .iter()
            .find(|listener| listener.named().as_str() == named)
            .expect("the feature should wire a listener of that name")
    }

    /// Hands a message from another feature to every listener that hears it, and settles what follows.
    pub async fn told(&self, message: Message) {
        for listener in &self.listeners {
            if listener.hears(&message.routing) {
                listener
                    .handle(&message)
                    .await
                    .expect("the listener should take this message");
            }
        }
        self.settle().await;
    }

    /// Delivers every message the readings told, until none is left.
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
