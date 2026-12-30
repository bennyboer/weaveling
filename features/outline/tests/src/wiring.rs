use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use access::{AccessAuthorizer, AccessError, HearsAccess, InMemoryAccess, KnownAccess, Role};
use admission::Routes;
use async_trait::async_trait;
use belongings::InMemoryBelongings;
use chores::{Chore, InMemoryChoreLeases};
use clock::Clock;
use eventsourcing::{AccountId, InMemoryEventStore, Version};
use inbox::InMemoryInbox;
use live::Topic;
use messaging::{
    DeliveryConsumer, Failure, Handler, InMemoryDeliveries, InProcessDispatcher, Listener, Message,
    WithoutInbox,
};
use outbox::{InMemoryOutbox, Outbox};
use outline_catalog::InMemoryOutlineCatalog;
use outline_contract::{OutlineStateDTO, STATE_CHANGED};
use outline_core::{OutlineEvent, OutlinesCore};
use projects_support::InMemoryKnownProjects;
use rebuilds_support::InMemoryRebuildRuns;
use registry::InMemoryRegistry;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transaction};
use wiring::{Context, Heard, Messaging, Secrets};

const CATALOGUING: &str = "catalogue-outline";
const INDEXING: &str = "index-attachments";
const DETACHING_DELETED_IDEAS: &str = "detach-deleted-idea";
const DETACHING_DELETED_SCENES: &str = "detach-deleted-scene";
const DETACHING_EVERYWHERE: &str = "detach-everywhere";
const DETACHING_THE_GONE: &str = "detach-gone-attachments";
const REMEMBERING_PROJECTS_OF_IDEAS: &str = "outline-remember-projects-of-ideas";
const REMEMBERING_PROJECTS_OF_SCENES: &str = "outline-remember-projects-of-scenes";
const REMEMBERING_ROLES: &str = "outline-remember-roles";
const REMEMBERING_STANDING: &str = "outline-remember-standing";
const REBUILDING: &str = "rebuild-outline-lists";

/// Who may do what, as the feature heard it, where the projects the tests work in were started.
/// It fails while the list is down.
pub struct WhoMayDoWhat {
    kept: InMemoryAccess,
    pub down: AtomicBool,
}

/// The projects the tests work in, heard of as started.
pub const STARTED: &[&str] = &[
    "project_1",
    "project_2",
    "project_loom",
    "project_weft",
    "project_bench",
];

impl Default for WhoMayDoWhat {
    fn default() -> Self {
        Self {
            kept: InMemoryAccess::having_heard_of(STARTED),
            down: AtomicBool::default(),
        }
    }
}

impl WhoMayDoWhat {
    fn reachable(&self) -> Result<(), AccessError> {
        if self.down.load(Ordering::Acquire) {
            return Err(AccessError::Backend("the list is down".into()));
        }

        Ok(())
    }
}

#[async_trait]
impl KnownAccess for WhoMayDoWhat {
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

/// The states the outline told other features, in the order they were told.
#[derive(Default)]
pub struct StatesTold(Mutex<Vec<OutlineStateDTO>>);

impl StatesTold {
    pub fn told(&self) -> Vec<OutlineStateDTO> {
        self.0
            .lock()
            .expect("the states told are never poisoned")
            .clone()
    }

    pub fn last(&self) -> OutlineStateDTO {
        self.told()
            .pop()
            .expect("the outline should have told its state")
    }
}

#[async_trait]
impl Handler for StatesTold {
    const NAME: &'static str = "overhear-outline-states";
    const LISTENS_TO: &'static [&'static str] = &[STATE_CHANGED];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Fleeting;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        self.0
            .lock()
            .expect("the states told are never poisoned")
            .push(message.payload_as()?);

        Ok(())
    }
}

pub struct Wired {
    pub outlines: OutlinesCore,
    pub reopened: Box<dyn Fn() -> OutlinesCore + Send + Sync>,
    pub routes: Routes,
    pub topics: Vec<Arc<dyn Topic>>,
    pub store: Arc<InMemoryEventStore<OutlineEvent>>,
    pub outbox: Arc<InMemoryOutbox>,
    pub consuming: DeliveryConsumer,
    pub registry: Arc<InMemoryRegistry>,
    pub catalog: Arc<InMemoryOutlineCatalog>,
    pub tombstones: InMemoryTombstones,
    pub projects: Arc<InMemoryKnownProjects>,
    pub projector: Arc<dyn Listener>,
    pub indexer: Arc<dyn Listener>,
    pub on_idea_deleted: Arc<dyn Listener>,
    pub on_scene_deleted: Arc<dyn Listener>,
    pub detaching_everywhere: Arc<dyn Listener>,
    pub detaching_the_gone: Arc<dyn Listener>,
    pub remembering_projects_of_ideas: Arc<dyn Listener>,
    pub remembering_projects_of_scenes: Arc<dyn Listener>,
    pub remembering_roles: Arc<dyn Listener>,
    pub remembering_standing: Arc<dyn Listener>,
    pub rebuilds: Arc<InMemoryRebuildRuns>,
    pub rebuilding: Arc<dyn Chore>,
    pub access: Arc<WhoMayDoWhat>,
    pub states: Arc<StatesTold>,
    pub clock: Arc<dyn Clock>,
    told: AtomicU64,
}

pub fn a_workbench(clock: Arc<dyn Clock>) -> Wired {
    a_workbench_on(clock, false)
}

/// A feature with accounts.
/// Nobody but the system may do anything until the feature is told their role.
pub fn a_workbench_with_accounts(clock: Arc<dyn Clock>) -> Wired {
    a_workbench_on(clock, true)
}

/// A feature with accounts, where the author owns the first two projects.
/// Nobody else is a member.
pub async fn a_workbench_where_the_author_owns(clock: Arc<dyn Clock>) -> Wired {
    let wired = a_workbench_with_accounts(clock);
    for project in ["project_1", "project_2"] {
        wired.give(project, "author-7", Some(Role::Owner)).await;
    }

    wired
}

fn a_workbench_on(clock: Arc<dyn Clock>, with_accounts: bool) -> Wired {
    let access = Arc::new(WhoMayDoWhat::default());
    let deliveries = Arc::new(InMemoryDeliveries::new());
    let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
    let outbox = Arc::new(InMemoryOutbox::new(dispatcher.clone(), clock.clone()));
    let store = Arc::new(InMemoryEventStore::enqueuing_to(
        outbox.clone(),
        outline_messaging::message_for,
    ));
    let registry = Arc::new(InMemoryRegistry::new());
    let tombstones = InMemoryTombstones::new();
    let belongings = Arc::new(InMemoryBelongings::new(tombstones.clone()));
    let catalog = Arc::new(InMemoryOutlineCatalog::new(tombstones.clone()));
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let rebuilds = Arc::new(InMemoryRebuildRuns::new());
    let ports = outline_wiring::Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        events: store.clone(),
        transactions: Arc::new(InMemoryTransactions::new()),
        catalog: catalog.clone(),
        tombstones: Arc::new(tombstones.clone()),
        registry: registry.clone(),
        belongings: belongings.clone(),
        projects: projects.clone(),
        heard: Heard {
            access: AccessAuthorizer::new(access.clone()),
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
    let wired = outline_wiring::wire(&ports, &context);
    let afresh = {
        let store = store.clone();
        let catalog = catalog.clone();
        let tombstones = tombstones.clone();
        let outbox = outbox.clone();
        let registry = registry.clone();
        let belongings = belongings.clone();
        let projects = projects.clone();
        let clock = context.clock.clone();
        let publisher = dispatcher.clone();
        let kept = ports.heard.access.clone();

        move || {
            outline_wiring::core(
                &outline_wiring::Ports {
                    chore_leases: Arc::new(InMemoryChoreLeases::new()),
                    events: store.clone(),
                    transactions: Arc::new(InMemoryTransactions::new()),
                    catalog: catalog.clone(),
                    tombstones: Arc::new(tombstones.clone()),
                    registry: registry.clone(),
                    belongings: belongings.clone(),
                    projects: projects.clone(),
                    heard: Heard {
                        access: kept.clone(),
                        inbox: Arc::new(InMemoryInbox::new(clock.clone())),
                    },
                    outbox: outbox.clone(),
                    rebuilds: Arc::new(InMemoryRebuildRuns::new()),
                },
                &Context {
                    with_accounts,
                    clock: clock.clone(),
                    messaging: Messaging::in_process(publisher.clone()),
                    secrets: Secrets::drawn(),
                },
            )
        }
    };

    for listener in &wired.listeners {
        dispatcher.listen(listener.clone());
    }
    let states = Arc::new(StatesTold::default());
    dispatcher.listen(states.clone());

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
    let on_idea_deleted = named(DETACHING_DELETED_IDEAS);
    let on_scene_deleted = named(DETACHING_DELETED_SCENES);
    let detaching_everywhere = named(DETACHING_EVERYWHERE);
    let detaching_the_gone = named(DETACHING_THE_GONE);
    let remembering_projects_of_ideas = named(REMEMBERING_PROJECTS_OF_IDEAS);
    let remembering_projects_of_scenes = named(REMEMBERING_PROJECTS_OF_SCENES);
    let remembering_roles = named(REMEMBERING_ROLES);
    let remembering_standing = named(REMEMBERING_STANDING);
    let rebuilding = wired
        .chores
        .iter()
        .find(|chore| chore.named() == REBUILDING)
        .cloned()
        .expect("the feature should wire the rebuild of its lists");

    Wired {
        outlines: outline_wiring::core(&ports, &context),
        reopened: Box::new(afresh),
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
        on_scene_deleted,
        detaching_everywhere,
        detaching_the_gone,
        remembering_projects_of_ideas,
        remembering_projects_of_scenes,
        remembering_roles,
        remembering_standing,
        rebuilds,
        rebuilding,
        access,
        states,
        clock: context.clock.clone(),
        told: AtomicU64::new(0),
    }
}

impl Wired {
    /// Tells the outline an account's role in a project, or that the account is no longer a member.
    /// Each message has a newer version than the last.
    pub async fn give(&self, project: &str, account: &str, role: Option<Role>) {
        let version = self.told.fetch_add(1, Ordering::AcqRel) + 1;
        self.outlines
            .remember_role(
                None,
                project,
                &AccountId::from(account),
                Version::of(version),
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
