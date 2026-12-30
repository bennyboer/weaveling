use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use access::{AccessAuthorizer, AccessError, HearsAccess, InMemoryAccess, KnownAccess, Role};
use admission::Routes;
use async_trait::async_trait;
use belongings::InMemoryBelongings;
use boards_catalog::InMemoryBoardCatalog;
use boards_core::{BoardEvent, BoardsCore};
use chores::{Chore, InMemoryChoreLeases};
use clock::Clock;
use eventsourcing::{AccountId, InMemoryEventStore, Version};
use inbox::InMemoryInbox;
use live::Topic;
use messaging::{DeliveryConsumer, InMemoryDeliveries, InProcessDispatcher, Listener};
use outbox::{InMemoryOutbox, Outbox};
use projects_support::InMemoryKnownProjects;
use rebuilds_support::InMemoryRebuildRuns;
use registry::InMemoryRegistry;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transaction};
use wiring::{Context, Heard, Messaging, Secrets};

const CATALOGUING: &str = "catalogue-board";
const INDEXING: &str = "index-pinned-ideas";
const UNPINNING_DELETED_IDEAS: &str = "unpin-deleted-idea";
const LETTING_GO_EVERYWHERE: &str = "let-go-of-deleted-idea-everywhere";
const LETTING_GO_OF_THE_GONE: &str = "let-go-of-gone-ideas";
const REMEMBERING_PROJECTS_OF_IDEAS: &str = "boards-remember-projects-of-ideas";
const REBUILDING: &str = "rebuild-board-lists";

pub struct Wired {
    pub boards: BoardsCore,
    pub routes: Routes,
    pub topics: Vec<Arc<dyn Topic>>,
    pub store: Arc<InMemoryEventStore<BoardEvent>>,
    pub outbox: Arc<InMemoryOutbox>,
    pub consuming: DeliveryConsumer,
    pub registry: Arc<InMemoryRegistry>,
    pub catalog: Arc<InMemoryBoardCatalog>,
    pub tombstones: InMemoryTombstones,
    pub projects: Arc<InMemoryKnownProjects>,
    pub projector: Arc<dyn Listener>,
    pub indexer: Arc<dyn Listener>,
    pub on_idea_deleted: Arc<dyn Listener>,
    pub letting_go_everywhere: Arc<dyn Listener>,
    pub letting_go_of_the_gone: Arc<dyn Listener>,
    pub remembering_projects_of_ideas: Arc<dyn Listener>,
    pub rebuilds: Arc<InMemoryRebuildRuns>,
    pub rebuilding: Arc<dyn Chore>,
    pub clock: Arc<dyn Clock>,
    told: AtomicU64,
}

/// Boards without accounts, where everyone may do everything in the projects the tests work in, as they were started.
pub fn a_workbench(clock: Arc<dyn Clock>) -> Wired {
    a_workbench_keeping(
        clock,
        Arc::new(InMemoryAccess::having_heard_of(STARTED)),
        false,
    )
}

/// The projects the tests work in, heard of as started.
pub const STARTED: &[&str] = &[
    "project_1",
    "project_2",
    "project_mine",
    "project_theirs",
    "project_loom",
];

/// Boards with accounts, where who may do what is stored in the boards' own access records.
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
        boards_messaging::message_for,
    ));
    let registry = Arc::new(InMemoryRegistry::new());
    let tombstones = InMemoryTombstones::new();
    let catalog = Arc::new(InMemoryBoardCatalog::new(tombstones.clone()));
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let rebuilds = Arc::new(InMemoryRebuildRuns::new());
    let ports = boards_wiring::Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        events: store.clone(),
        transactions: Arc::new(InMemoryTransactions::new()),
        catalog: catalog.clone(),
        tombstones: Arc::new(tombstones.clone()),
        registry: registry.clone(),
        belongings: Arc::new(InMemoryBelongings::new(tombstones.clone())),
        projects: projects.clone(),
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
    let wired = boards_wiring::wire(&ports, &context);

    for listener in &wired.listeners {
        dispatcher.listen(listener.clone());
    }

    let named = |wanted: &str| {
        wired
            .listeners
            .iter()
            .find(|listener| listener.named().as_str() == wanted)
            .cloned()
            .unwrap_or_else(|| panic!("the feature should wire a {wanted} listener"))
    };
    let projector = named(CATALOGUING);
    let indexer = named(INDEXING);
    let on_idea_deleted = named(UNPINNING_DELETED_IDEAS);
    let letting_go_everywhere = named(LETTING_GO_EVERYWHERE);
    let letting_go_of_the_gone = named(LETTING_GO_OF_THE_GONE);
    let remembering_projects_of_ideas = named(REMEMBERING_PROJECTS_OF_IDEAS);
    let rebuilding = wired
        .chores
        .iter()
        .find(|chore| chore.named() == REBUILDING)
        .cloned()
        .expect("the feature should wire the rebuild of its lists");

    Wired {
        boards: boards_wiring::core(&ports, &context),
        routes: wired
            .routes
            .merge(live::live_socket(live::Topics::of(wired.topics.clone()))),
        topics: wired.topics,
        store,
        outbox,
        consuming: DeliveryConsumer::new(dispatcher.clone(), deliveries, context.clock.clone()),
        registry,
        catalog,
        tombstones,
        projects,
        projector,
        indexer,
        on_idea_deleted,
        letting_go_everywhere,
        letting_go_of_the_gone,
        remembering_projects_of_ideas,
        rebuilds,
        rebuilding,
        clock: context.clock.clone(),
        told: AtomicU64::new(0),
    }
}

impl Wired {
    /// Tells the boards an account's role in a project, or that the account is no longer a member.
    /// Each message has a newer version than the last.
    pub async fn give(&self, project: &str, account: &AccountId, role: Option<Role>) {
        self.boards
            .remember_role(
                None,
                project,
                account,
                Version::of(self.told.fetch_add(1, Ordering::AcqRel) + 1),
                role,
            )
            .await
            .expect("remembering a role should succeed");
    }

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

/// Who may do what, stored in memory.
/// It can be made unreachable.
#[derive(Default)]
pub struct Faltering {
    kept: InMemoryAccess,
    pub down: AtomicBool,
}

impl Faltering {
    fn reachable(&self) -> Result<(), AccessError> {
        if self.down.load(Ordering::Acquire) {
            return Err(AccessError::Backend("the list is down".into()));
        }

        Ok(())
    }
}

#[async_trait]
impl KnownAccess for Faltering {
    async fn remember_role(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_role(transaction, project, account, version, role, at)
            .await
    }

    async fn remember_disbanded(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_disbanded(transaction, project, version, at)
            .await
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_trash(transaction, project, version, in_the_trash)
            .await
    }

    async fn remember_operator(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        operator: bool,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.kept
            .remember_operator(transaction, account, version, operator, at)
            .await
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccessError> {
        self.kept
            .forget_tombstones_laid_before(transaction, before, at_most)
            .await
    }

    async fn role_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Role>, AccessError> {
        self.reachable()?;
        self.kept.role_of(within, project, account).await
    }

    async fn membership_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError> {
        self.reachable()?;
        self.kept
            .membership_version_of(within, project, account)
            .await
    }

    async fn leaving_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError> {
        self.reachable()?;
        self.kept.leaving_version_of(within, project, account).await
    }

    async fn is_in_the_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError> {
        self.reachable()?;
        self.kept.is_in_the_trash(within, project).await
    }

    async fn is_heard_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError> {
        self.reachable()?;
        self.kept.is_heard_of(within, project).await
    }

    async fn projects_of(&self, account: &AccountId) -> Result<Vec<String>, AccessError> {
        self.reachable()?;
        self.kept.projects_of(account).await
    }

    async fn trash_owned_by(&self, account: &AccountId) -> Result<Vec<String>, AccessError> {
        self.reachable()?;
        self.kept.trash_owned_by(account).await
    }

    async fn share_a_project(
        &self,
        one: &AccountId,
        other: &AccountId,
    ) -> Result<bool, AccessError> {
        self.reachable()?;
        self.kept.share_a_project(one, other).await
    }

    async fn operates(&self, account: &AccountId) -> Result<bool, AccessError> {
        self.reachable()?;
        self.kept.operates(account).await
    }

    async fn owners_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError> {
        self.reachable()?;
        self.kept.owners_of(project).await
    }

    async fn members_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError> {
        self.reachable()?;
        self.kept.members_of(project).await
    }
}
