use std::sync::Arc;

use blocks_catalog::{InMemoryBlockCatalog, InMemoryKnownProjects};
use blocks_core::{BlocksCore, KnownProjects, ProjectLink};
use clock::Clock;
use eventsourcing::{AccountId, Agent, InMemoryEventStore, Version};
use inbox::{InMemoryInbox, Inboxed, KeptHandler};
use registry::InMemoryRegistry;
use transacting::{InMemoryTransactions, Transactions};

pub const THE_LOOM: &str = "project_loom";
pub const THE_SHED: &str = "project_shed";

pub struct Wired {
    pub blocks: BlocksCore,
    pub projects: Arc<InMemoryKnownProjects>,
    pub transactions: Arc<InMemoryTransactions>,
    pub clock: Arc<dyn Clock>,
}

/// Blocks kept in memory, knowing the loom and the shed by their names.
pub async fn a_workbench() -> Wired {
    let clock: Arc<dyn Clock> = Arc::new(clock::FixedClock::new(clock::at(1_000)));
    let transactions = Arc::new(InMemoryTransactions::new());
    let projects = Arc::new(InMemoryKnownProjects::new());
    let blocks = BlocksCore::new(
        Arc::new(InMemoryEventStore::new()),
        transactions.clone(),
        Arc::new(InMemoryRegistry::new()),
        Arc::new(InMemoryBlockCatalog::new()),
        projects.clone(),
        clock.clone(),
    );
    let wired = Wired {
        blocks,
        projects,
        transactions,
        clock,
    };
    crate::wiring::known(&wired, THE_LOOM, "The Loom").await;
    crate::wiring::known(&wired, THE_SHED, "The Shed").await;

    wired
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
        .remember(
            &mut transaction,
            &ProjectLink::from(project),
            name,
            Version::of(1),
        )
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
        .lay_tombstone(
            &mut transaction,
            &ProjectLink::from(project),
            wired.clock.now(),
        )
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
