use std::sync::Arc;

use blocks_catalog::{InMemoryBlockCatalog, InMemoryKnownAccounts};
use blocks_core::{
    AddressKey, BlockEvent, BlockStores, BlocksCore, Guards, ProjectParts, Remembered,
};
use clock::{Clock, FixedClock};
use eventsourcing::{AccountId, Agent, InMemoryEventStore, Version};
use inbox::{InMemoryInbox, Inboxed, KeptHandler};
use messaging::{FakePublisher, Listener, Message};
use outbox::{InMemoryOutbox, Outbox};
use projects_support::{InMemoryKnownProjects, KnownProjects};
use registry::InMemoryRegistry;
use throttling::InMemoryThrottles;
use tombstones::InMemoryTombstones;
use transacting::{InMemoryTransactions, Transactions};

pub const THE_LOOM: &str = "project_loom";
pub const THE_SHED: &str = "project_shed";

pub struct Wired {
    pub blocks: BlocksCore,
    pub projects: Arc<InMemoryKnownProjects>,
    pub transactions: Arc<InMemoryTransactions>,
    pub outbox: Arc<InMemoryOutbox>,
    pub published: Arc<FakePublisher>,
    pub clock: Arc<FixedClock>,
    pub address_key: AddressKey,
    pub events: Arc<InMemoryEventStore<BlockEvent>>,
}

/// Blocks kept in memory, knowing the loom and the shed by their names.
pub async fn a_workbench() -> Wired {
    let clock = Arc::new(FixedClock::new(clock::at(1_000)));
    let transactions = Arc::new(InMemoryTransactions::new());
    let tombstones = InMemoryTombstones::new();
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let address_key = AddressKey::drawn();
    let throttles = Arc::new(InMemoryThrottles::default());
    let events = Arc::new(InMemoryEventStore::new());
    let blocks = BlocksCore::new(
        BlockStores {
            store: events.clone(),
            transactions: transactions.clone(),
            registry: Arc::new(InMemoryRegistry::new()),
            catalog: Arc::new(InMemoryBlockCatalog::new()),
            tombstones: Arc::new(tombstones.clone()),
        },
        Remembered {
            projects: ProjectParts::of(projects.clone()),
            accounts: Arc::new(InMemoryKnownAccounts::new(tombstones)),
        },
        Guards {
            throttles: throttles.clone(),
            address_key: address_key.clone(),
        },
        clock.clone(),
    );
    let published = Arc::new(FakePublisher::default());
    let wired = Wired {
        blocks,
        projects,
        transactions,
        outbox: Arc::new(InMemoryOutbox::new(published.clone(), clock.clone())),
        published,
        clock,
        address_key,
        events,
    };
    crate::wiring::known(&wired, THE_LOOM, "The Loom").await;
    crate::wiring::known(&wired, THE_SHED, "The Shed").await;

    wired
}

impl Wired {
    /// The follow-ups asked for so far, once the outbox delivered them.
    pub async fn follow_ups(&self) -> Vec<Message> {
        self.outbox
            .deliver(100)
            .await
            .expect("delivering should succeed");

        self.published.heard()
    }

    /// Hands every follow-up asked for to the listeners that hear it, until none asks for more.
    pub async fn followed_up_by(&self, listeners: &[&dyn Listener]) {
        let mut handed = 0;
        loop {
            let follow_ups = self.follow_ups().await;
            if follow_ups.len() == handed {
                return;
            }
            for follow_up in &follow_ups[handed..] {
                for listener in listeners {
                    if listener.hears(&follow_up.routing) {
                        listener
                            .handle(follow_up)
                            .await
                            .expect("a follow-up is taken in");
                    }
                }
            }
            handed = follow_ups.len();
        }
    }
}

/// Remembers a project by its name, as when it is heard of.
pub async fn known(wired: &Wired, project: &str, name: &str) {
    let mut transaction = wired
        .transactions
        .begin()
        .await
        .expect("a transaction begins");
    wired
        .projects
        .remember_name(&mut transaction, project, name, Version::of(1))
        .await
        .expect("the project is remembered");
    transaction
        .finish()
        .await
        .expect("the transaction finishes");
}

/// Forgets a project, as when it is heard to be deleted.
pub async fn deleted(wired: &Wired, project: &str) {
    let mut transaction = wired
        .transactions
        .begin()
        .await
        .expect("a transaction begins");
    wired
        .projects
        .forget(&mut transaction, project, wired.clock.now())
        .await
        .expect("the project is forgotten");
    transaction
        .finish()
        .await
        .expect("the transaction finishes");
}

/// A listener taking its messages in through an inbox of its own, as the feature wires it.
pub fn inboxed<H: KeptHandler>(handler: H) -> Inboxed<H> {
    Inboxed::new(
        handler,
        Arc::new(InMemoryTransactions::new()),
        Arc::new(InMemoryInbox::new(Arc::new(clock::FixedClock::new(
            clock::at(1_000),
        )))),
    )
}

pub fn ada() -> Agent {
    Agent::Account(AccountId::from("account_ada".to_owned()))
}

pub fn grace() -> Agent {
    Agent::Account(AccountId::from("account_grace".to_owned()))
}
