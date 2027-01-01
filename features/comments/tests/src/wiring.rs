use std::ops::Deref;
use std::sync::Arc;

use access::{AccessAuthorizer, HearsAccess, Role};
use accounts_support::{HearsAccountNames, InMemoryAccountPeople};
use admission::Routes;
use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use chores::{Chore, InMemoryChoreLeases};
use clock::{Clock, TickingClock};
use comments_catalog::{
    InMemoryCommentCatalog, InMemoryDraftsDropped, InMemoryKnownGuests, InMemoryKnownProjectGuests,
    InMemoryPendingDraftCatalog, InMemoryWatchCatalog,
};
use comments_core::{
    AccountParts, CommentEvent, CommentsCore, KnownReadingCopy, ProjectLink, ReadingCopyLink,
    ReadingCopyParts, WatchCatalog,
};
use eventsourcing::{AccountId, Agent, InMemoryEventStore, Version};
use guests_support::InMemoryGuestAccess;
use inbox::InMemoryInbox;
use limits::InMemoryThrottles;
use live::{Broadcaster, Topics};
use messaging::{DeliveryConsumer, InMemoryDeliveries, InProcessDispatcher, Listener, Message};
use outbox::{InMemoryOutbox, Outbox};
use rebuilds_support::InMemoryRebuildRuns;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use trash_keeping::{InMemoryTrash, Trash};
use wiring::{Context, Heard, Messaging, Secrets};

use crate::counting::CountedAccess;
use crate::late_heard::LateHeardCopies;
use crate::support::{CLOSING_COPY, NOW, READING_COPY};

const REBUILDING: &str = "rebuild-comments-lists";
const PURGING: &str = "purge-the-comments-trash";

/// The comments feature as it runs: wired as the service wires it, its events published,
/// and its catalog kept by its listeners once a request lets what was published settle, before and after each one.
#[derive(Clone)]
pub struct Fed {
    core: CommentsCore,
    routes: Routes,
    listeners: Vec<Arc<dyn Listener>>,
    events: Arc<InMemoryEventStore<CommentEvent>>,
    outbox: Arc<InMemoryOutbox>,
    consuming: Arc<DeliveryConsumer>,
    watchers: Arc<InMemoryWatchCatalog>,
    catalog: Arc<InMemoryCommentCatalog>,
    rebuilds: Arc<InMemoryRebuildRuns>,
    rebuilding: Arc<dyn Chore>,
    trash: Arc<InMemoryTrash>,
    purging: Arc<dyn Chore>,
    guests: Arc<InMemoryKnownGuests>,
    project_guests: Arc<InMemoryKnownProjectGuests>,
    guest_access: Arc<InMemoryGuestAccess>,
    access: Arc<CountedAccess>,
    copies: Arc<LateHeardCopies>,
}

impl Deref for Fed {
    type Target = CommentsCore;

    fn deref(&self) -> &CommentsCore {
        &self.core
    }
}

/// The comments feature from `NOW` on, on a clock that moves on a millisecond each time it is read.
pub async fn a_workbench() -> Fed {
    a_workbench_on(Arc::new(TickingClock::at(clock::at(NOW)))).await
}

/// The comments feature with accounts on a clock a test may move, having heard that the loom, the weft and the closing copy
/// were made of the loom project, the closing one open for a day, and the shuttle copy of another;
/// that ada and bea signed up as Ada and Bea; that ada owns the loom project, otto and hedy write it,
/// and bea reads it; and that ada owns the shuttle project, of which bea is no member.
pub async fn a_workbench_on(clock: Arc<dyn Clock>) -> Fed {
    let fed = wired(clock.clone()).await;
    fed.hear_the_members().await;
    for (copy, project, open_until) in [
        (READING_COPY, "project_loom", None),
        ("copy_weft", "project_loom", None),
        (
            CLOSING_COPY,
            "project_loom",
            Some(clock::at(NOW + 24 * 60 * 60)),
        ),
        ("copy_shuttle", "project_shuttle", None),
    ] {
        fed.heard_of(copy, project, open_until).await;
    }

    fed
}

/// The comments feature wired over ports kept in memory, having heard nothing yet.
async fn wired(clock: Arc<dyn Clock>) -> Fed {
    let deliveries = Arc::new(InMemoryDeliveries::new());
    let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
    let outbox = Arc::new(InMemoryOutbox::new(dispatcher.clone(), clock.clone()));
    let events = Arc::new(InMemoryEventStore::enqueuing_to(
        outbox.clone(),
        comments_messaging::message_for,
    ));
    let watchers = Arc::new(InMemoryWatchCatalog::new());
    let catalog = Arc::new(InMemoryCommentCatalog::new());
    let rebuilds = Arc::new(InMemoryRebuildRuns::new());
    let tombstones = InMemoryTombstones::new();
    let guests = Arc::new(InMemoryKnownGuests::new(tombstones.clone()));
    let project_guests = Arc::new(InMemoryKnownProjectGuests::new(tombstones.clone()));
    let guest_access = Arc::new(InMemoryGuestAccess::new(tombstones.clone()));
    let access = Arc::new(CountedAccess::default());
    let copies = Arc::new(LateHeardCopies::new(tombstones.clone()));
    let trash = Arc::new(InMemoryTrash::new());
    let ports = comments_wiring::Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        comments: catalog.clone(),
        reading_copies: ReadingCopyParts::of(copies.clone()),
        pending_drafts: Arc::new(InMemoryPendingDraftCatalog::new()),
        drafts_dropped: Arc::new(InMemoryDraftsDropped::new(copies.as_kept())),
        accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
        guests: guests.clone(),
        outlines: Arc::new(outline_support::InMemoryKnownOutlines::new(
            tombstones.clone(),
        )),
        project_guests: project_guests.clone(),
        guest_access: guest_access.clone(),
        events: events.clone(),
        watches: Arc::new(InMemoryEventStore::enqueuing_to(
            outbox.clone(),
            comments_messaging::watches_message_for,
        )),
        watchers: watchers.clone(),
        tombstones: Arc::new(tombstones),
        trash: trash.clone(),
        transactions: Arc::new(InMemoryTransactions::new()),
        heard: Heard {
            access: AccessAuthorizer::new(access.clone()),
            inbox: Arc::new(InMemoryInbox::new(clock.clone())),
        },
        outbox: outbox.clone(),
        rebuilds: rebuilds.clone(),
        throttles: Arc::new(InMemoryThrottles::default()),
        commenting: comments_core::COMMENTING_ALLOWED,
    };
    let context = Context {
        with_accounts: true,
        clock,
        messaging: Messaging::in_process(dispatcher.clone()),
        secrets: Secrets::drawn(),
    };
    let wired = comments_wiring::wire(&ports, &context)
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
    let purging = wired
        .chores
        .iter()
        .find(|chore| chore.named() == PURGING)
        .cloned()
        .expect("the feature should wire the purge of its trash");

    Fed {
        core: comments_wiring::core(&ports, &context, live::Teller::new(Broadcaster::new())),
        routes: wired
            .routes
            .merge(live::live_socket(Topics::of(wired.topics))),
        listeners: wired.listeners,
        events,
        outbox,
        consuming: Arc::new(DeliveryConsumer::new(
            dispatcher,
            deliveries,
            context.clock.clone(),
        )),
        watchers,
        catalog,
        rebuilds,
        rebuilding,
        trash,
        purging,
        guests,
        project_guests,
        guest_access,
        access,
        copies,
    }
}

impl Fed {
    /// The store the feature keeps its pieces' events in, for a test to look into.
    pub fn events(&self) -> Arc<InMemoryEventStore<CommentEvent>> {
        self.events.clone()
    }

    /// The outbox the feature publishes through, for a listener under test to ask its follow-ups with.
    pub fn outbox(&self) -> Arc<dyn Outbox> {
        self.outbox.clone()
    }

    /// The list of who watches what, as its listener keeps it.
    pub fn watchers(&self) -> Arc<dyn WatchCatalog> {
        self.watchers.clone()
    }

    /// The comments catalog, as its listener keeps it.
    pub fn catalog(&self) -> Arc<InMemoryCommentCatalog> {
        self.catalog.clone()
    }

    /// Where the rebuilds of the feature's lists stand.
    pub fn rebuilds(&self) -> Arc<InMemoryRebuildRuns> {
        self.rebuilds.clone()
    }

    /// The chore that rebuilds the feature's lists.
    pub fn rebuilding(&self) -> Arc<dyn Chore> {
        self.rebuilding.clone()
    }

    /// The trash the comments members delete wait in.
    pub fn trash(&self) -> Arc<dyn Trash> {
        self.trash.clone()
    }

    /// The chore that deletes for good what lay in the trash past its time.
    pub fn purging(&self) -> Arc<dyn Chore> {
        self.purging.clone()
    }

    /// The reading copies heard of, for a test to let a copy be heard of just after a request looked for it.
    pub fn copies(&self) -> Arc<LateHeardCopies> {
        self.copies.clone()
    }

    /// How often whoever may read a project was asked for their role so far.
    pub fn roles_asked(&self) -> usize {
        self.access.roles_asked()
    }

    /// The names guests go by, as the feature keeps them.
    pub fn guests(&self) -> Arc<InMemoryKnownGuests> {
        self.guests.clone()
    }

    /// The guests of each project, as the feature keeps them.
    pub fn project_guests(&self) -> Arc<InMemoryKnownProjectGuests> {
        self.project_guests.clone()
    }

    /// What each guest was let in to, as the feature keeps it.
    pub fn guest_access(&self) -> Arc<InMemoryGuestAccess> {
        self.guest_access.clone()
    }

    /// The wired listener of that name.
    pub fn listener(&self, named: &str) -> &Arc<dyn Listener> {
        self.listeners
            .iter()
            .find(|listener| listener.named().as_str() == named)
            .expect("the feature should wire a listener of that name")
    }

    /// Hands a message another feature sent to every wired listener that hears it.
    pub async fn told(&self, message: &Message) {
        for listener in &self.listeners {
            if listener.hears(&message.routing) {
                listener
                    .handle(message)
                    .await
                    .expect("what is told is taken in");
            }
        }
    }

    /// Delivers what was published, and what that leads to, until nothing is left.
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

    /// The routes as the agent calls them, letting the feature settle before a request reads and after it writes,
    /// as a client a moment later would find it.
    pub fn settled_as(&self, agent: Agent) -> Router {
        self.unsettled_as(agent)
            .layer(middleware::from_fn_with_state(self.clone(), settled_around))
    }

    /// The routes as the agent calls them, letting nothing settle: what is written is not yet in the catalog.
    pub fn unsettled_as(&self, agent: Agent) -> Router {
        self.routes.clone().served_as(agent)
    }

    async fn hear_the_members(&self) {
        for (version, project, account, role) in [
            (1, "project_loom", "account_ada", Role::Owner),
            (2, "project_loom", "account_bea", Role::Reader),
            (3, "project_loom", "account_otto", Role::Author),
            (4, "project_loom", "account_hedy", Role::Author),
            (1, "project_shuttle", "account_ada", Role::Owner),
        ] {
            self.remember_role(
                None,
                project,
                &AccountId::from(account),
                Version::of(version),
                Some(role),
            )
            .await
            .expect("hearing a role should succeed");
        }
        for (account, name) in [("account_ada", "Ada"), ("account_bea", "Bea")] {
            self.remember_account_name(None, &AccountId::from(account), name)
                .await
                .expect("hearing a name should succeed");
        }
    }

    pub async fn heard_of(&self, copy: &str, project: &str, open_until: Option<OffsetDateTime>) {
        self.remember_reading_copy(
            None,
            &ReadingCopyLink::from(copy),
            &KnownReadingCopy {
                project: ProjectLink::from(project),
                open_until,
            },
            1,
        )
        .await
        .expect("hearing of a copy should succeed");
    }
}

async fn settled_around(State(fed): State<Fed>, request: Request, next: Next) -> Response {
    fed.settle().await;
    let response = next.run(request).await;
    fed.settle().await;

    response
}
