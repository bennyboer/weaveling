use guest_access::InMemoryGuestAccess;
use std::ops::Deref;
use std::sync::{Arc, Mutex};

use access::{HearsAccess, InMemoryAccess, KeptAccess, Role};
use account_names::{HearsAccountNames, InMemoryAccountNames};
use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum_test::{TestResponse, TestServer};
use clock::Clock;
use eventsourcing::{AccountId, Agent, GuestId};
use eventsourcing::{InMemoryEventStore, Version};
use feedback_catalog::{
    InMemoryFeedbackCatalog, InMemoryGuestNameCatalog, InMemoryKnownProjectGuestCatalog,
    InMemoryReadingCopyCatalog, InMemoryWatchCatalog,
};
use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, DraftFeedbackRequest, FeedbackDTO,
    ReadingCopyPlaceDTO,
};
use feedback_core::{
    FeedbackCore, FeedbackEvent, FeedbackFollowers, KnownReadingCopy, NobodyFollows, ProjectLink,
    ReadingCopyLink, WatchCatalog,
};
use feedback_rest::{GivenFeedbackChanges, TellingFollowers};
use inbox::{InMemoryInbox, Inboxed};
use live::{Broadcaster, Topics};
use messaging::{DeliveryConsumer, InMemoryDeliveries, InProcessDispatcher, Listener};
use outbox::{InMemoryOutbox, Outbox};
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use transacting::InMemoryTransactions;

pub const READING_COPY: &str = "copy_loom";

/// When the tests' clock stands, unless a test moves it.
pub const NOW: i64 = 1_700_000_000;

/// A copy of the loom project that closes a day after `NOW`.
pub const CLOSING_COPY: &str = "copy_closing";

/// A clock that moves on a millisecond each time it is read, so what happens one after another happens at times one after another,
/// as it does on a real clock; a test may set it to a time of its own.
#[derive(Debug)]
pub struct TickingClock {
    now: Mutex<OffsetDateTime>,
}

impl TickingClock {
    pub fn at(now: OffsetDateTime) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }

    pub fn set(&self, now: OffsetDateTime) {
        *self.now.lock().expect("clock lock poisoned") = now;
    }
}

impl Clock for TickingClock {
    fn now(&self) -> OffsetDateTime {
        let mut now = self.now.lock().expect("clock lock poisoned");
        let read = *now;
        *now += Duration::milliseconds(1);

        read
    }
}

/// The feedback feature as it runs: its events published, and its catalog kept by its listener
/// once a request lets what was published settle, before and after each one.
#[derive(Clone)]
pub struct Fed {
    core: FeedbackCore,
    outbox: Arc<InMemoryOutbox>,
    consuming: Arc<DeliveryConsumer>,
    watchers: Arc<InMemoryWatchCatalog>,
}

impl Deref for Fed {
    type Target = FeedbackCore;

    fn deref(&self) -> &FeedbackCore {
        &self.core
    }
}

impl Fed {
    /// The outbox the feature publishes through, for a listener under test to ask its follow-ups with.
    pub fn outbox(&self) -> Arc<dyn Outbox> {
        self.outbox.clone()
    }

    /// The list of who watches what, as its listener keeps it.
    pub fn watchers(&self) -> Arc<dyn WatchCatalog> {
        self.watchers.clone()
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

    /// Routes that let the feature settle before a request reads and after it writes, as a client a moment later would find it.
    fn settling(&self, routes: Router) -> Router {
        routes.layer(middleware::from_fn_with_state(self.clone(), settled_around))
    }
}

async fn settled_around(
    axum::extract::State(fed): axum::extract::State<Fed>,
    request: Request,
    next: Next,
) -> Response {
    fed.settle().await;
    let response = next.run(request).await;
    fed.settle().await;

    response
}

/// The feedback feature from `NOW` on.
pub async fn feedback() -> Fed {
    feedback_on(Arc::new(TickingClock::at(clock::at(NOW)))).await
}

/// The feedback feature on a clock a test may move, having heard that the loom, the weft and the closing copy
/// were made of the loom project, the closing one open for a day, and the shuttle copy of another;
/// that ada and bea signed up as Ada and Bea; that ada owns the loom project, otto and hedy write it,
/// and bea reads it; and that ada owns the shuttle project, of which bea is no member.
pub async fn feedback_on(clock: Arc<TickingClock>) -> Fed {
    feedback_keeping(clock, Arc::new(NobodyFollows)).await
}

/// The feedback feature at `NOW` with the event store it keeps its pieces in, for a test to look into.
pub async fn feedback_with_events() -> (Fed, Arc<InMemoryEventStore<FeedbackEvent>>) {
    let (feedback, events) = feedback_publishing(
        Arc::new(TickingClock::at(clock::at(NOW))),
        Arc::new(NobodyFollows),
    )
    .await;

    (feedback, events)
}

/// The feedback, telling whoever follows its projects live on the broadcaster it answers with.
pub async fn feedback_followed() -> (Fed, Broadcaster<GivenFeedbackChanges>) {
    let broadcaster = Broadcaster::new();
    let feedback = feedback_keeping(
        Arc::new(TickingClock::at(clock::at(NOW))),
        Arc::new(TellingFollowers::new(broadcaster.clone())),
    )
    .await;

    (feedback, broadcaster)
}

/// The live socket an account follows the feedback on.
pub fn socket_as(
    feedback: &Fed,
    broadcaster: &Broadcaster<GivenFeedbackChanges>,
    account: &str,
) -> TestServer {
    TestServer::builder().http_transport().build(
        feedback.settling(
            live::live_socket(Topics::of(vec![feedback_rest::topic(
                feedback.core.clone(),
                broadcaster.clone(),
            )]))
            .served_as(Agent::Account(AccountId::from(account))),
        ),
    )
}

async fn feedback_keeping(clock: Arc<TickingClock>, followers: Arc<dyn FeedbackFollowers>) -> Fed {
    feedback_publishing(clock, followers).await.0
}

/// The feature publishing its events to its catalog's listener, and the store it keeps them in.
async fn feedback_publishing(
    clock: Arc<TickingClock>,
    followers: Arc<dyn FeedbackFollowers>,
) -> (Fed, Arc<InMemoryEventStore<FeedbackEvent>>) {
    let deliveries = Arc::new(InMemoryDeliveries::new());
    let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
    let outbox = Arc::new(InMemoryOutbox::new(dispatcher.clone(), clock.clone()));
    let events = Arc::new(InMemoryEventStore::enqueuing_to(
        outbox.clone(),
        feedback_messaging::message_for,
    ));
    let transactions = Arc::new(InMemoryTransactions::new());
    let access = KeptAccess::new(Arc::new(InMemoryAccess::new()));
    let watchers = Arc::new(InMemoryWatchCatalog::new());
    let core = FeedbackCore::new(
        events.clone(),
        Arc::new(InMemoryFeedbackCatalog::new()),
        Arc::new(InMemoryReadingCopyCatalog::new()),
        Arc::new(InMemoryAccountNames::new()),
        Arc::new(InMemoryGuestNameCatalog::new()),
        Arc::new(InMemoryKnownProjectGuestCatalog::new()),
        Arc::new(InMemoryGuestAccess::new()),
        followers,
        Arc::new(InMemoryEventStore::enqueuing_to(
            outbox.clone(),
            feedback_messaging::watches_message_for,
        )),
        watchers.clone(),
        transactions.clone(),
        access.clone(),
        Arc::new(access),
        clock.clone(),
    );
    let cataloguing: Arc<dyn Listener> = Arc::new(Inboxed::new(
        feedback_messaging::CatalogueFeedbackListener::new(
            core.clone(),
            outbox.clone(),
            clock.clone(),
        ),
        transactions.clone(),
        Arc::new(InMemoryInbox::new(clock.clone())),
    ));
    dispatcher.listen(cataloguing);
    dispatcher.listen(Arc::new(Inboxed::new(
        feedback_messaging::CatalogueWatchesListener::new(core.clone()),
        transactions.clone(),
        Arc::new(InMemoryInbox::new(clock.clone())),
    )));
    dispatcher.listen(Arc::new(
        feedback_messaging::StopWatchingDeletedThreadsListener::new(core.clone()),
    ));
    dispatcher.listen(Arc::new(Inboxed::new(
        feedback_messaging::WatchThreadsWrittenInListener::new(core.clone()),
        transactions,
        Arc::new(InMemoryInbox::new(clock.clone())),
    )));
    dispatcher.listen(Arc::new(
        feedback_messaging::EraseOrphanedFeedbackListener::new(core.clone()),
    ));
    dispatcher.listen(Arc::new(
        feedback_messaging::EraseCommentsOfDeletedAccountListener::new(core.clone()),
    ));
    let feedback = Fed {
        core,
        outbox,
        consuming: Arc::new(DeliveryConsumer::new(dispatcher, deliveries, clock)),
        watchers,
    };
    for (version, project, account, role) in [
        (1, "project_loom", "account_ada", Role::Owner),
        (2, "project_loom", "account_bea", Role::Reader),
        (3, "project_loom", "account_otto", Role::Author),
        (4, "project_loom", "account_hedy", Role::Author),
        (1, "project_shuttle", "account_ada", Role::Owner),
    ] {
        feedback
            .remember_role(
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
        feedback
            .remember_account_name(None, &AccountId::from(account), name)
            .await
            .expect("hearing a name should succeed");
    }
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
        heard_of(&feedback, copy, project, open_until).await;
    }

    (feedback, events)
}

async fn heard_of(
    feedback: &FeedbackCore,
    copy: &str,
    project: &str,
    open_until: Option<OffsetDateTime>,
) {
    feedback
        .remember_reading_copy(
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

/// The routes as an account calls them, letting nothing settle: what is written is not yet in the catalog.
pub fn unsettled_as(feedback: &Fed, account: &str) -> TestServer {
    TestServer::new(
        feedback_rest::router(feedback.core.clone())
            .served_as(Agent::Account(AccountId::from(account))),
    )
}

pub fn as_(feedback: &Fed, account: &str) -> TestServer {
    TestServer::new(
        feedback.settling(
            feedback_rest::router(feedback.core.clone())
                .served_as(Agent::Account(AccountId::from(account))),
        ),
    )
}

/// The routes as a guest calls them, letting the feature settle, as `as_` does for an account.
pub fn as_guest(feedback: &Fed, guest: &str) -> TestServer {
    TestServer::new(feedback.settling(
        feedback_rest::router(feedback.core.clone()).served_as(Agent::Guest(GuestId::from(guest))),
    ))
}

pub fn in_the_copy(place: ReadingCopyPlaceDTO) -> AboutDTO {
    AboutDTO::ReadingCopy {
        reading_copy: READING_COPY.to_owned(),
        place,
    }
}

pub fn a_passage() -> AboutDTO {
    in_the_copy(ReadingCopyPlaceDTO::Passage {
        scene: "scene_harbour".to_owned(),
        block_path: vec![0],
        from: 4,
        to: 9,
        quote: "boats".to_owned(),
    })
}

/// A comment of one plain paragraph.
pub fn saying(text: &str) -> Vec<CommentBlockDTO> {
    vec![CommentBlockDTO::Paragraph {
        runs: vec![CommentRunDTO::Text {
            text: text.to_owned(),
            emphasis: false,
            strong: false,
            link: None,
        }],
    }]
}

pub async fn drafted(
    server: &TestServer,
    about: AboutDTO,
    comment: Vec<CommentBlockDTO>,
) -> FeedbackDTO {
    let response = server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            about,
            kind: feedback_contract::FeedbackKindDTO::Comment,
            comment,
        })
        .await;
    response.assert_status(StatusCode::CREATED);

    response.json::<FeedbackDTO>()
}

/// What one sees on the copy: everyone's feedback submitted, then one's own drafts, as the reading view asks for both.
pub async fn on_the_copy(server: &TestServer) -> Vec<FeedbackDTO> {
    let mut seen = Vec::new();
    for asked in [
        format!("/feedback/on?subjects=reading_copy:{READING_COPY}"),
        format!("/feedback/drafts?subjects=reading_copy:{READING_COPY}"),
    ] {
        let response = server.get(&asked).await;
        response.assert_status_ok();
        seen.extend(response.json::<Vec<FeedbackDTO>>());
    }

    seen
}

pub fn refusal(response: &TestResponse) -> Value {
    response.json::<Value>()["type"].clone()
}

/// Submits one's drafts on a copy together, as the client does: by the ids of the drafts it shows.
pub async fn submitting_on(server: &TestServer, copy: &str) -> TestResponse {
    let drafts = server
        .get(&format!("/feedback/drafts?subjects=reading_copy:{copy}"))
        .await
        .json::<Vec<FeedbackDTO>>();

    server
        .post("/feedback/submitted")
        .json(&feedback_contract::SubmitDraftsRequest {
            drafts: drafts.into_iter().map(|draft| draft.id).collect(),
        })
        .await
}
