use std::sync::Arc;

use chores::{Chore, InMemoryChoreLeases};
use clock::FixedClock;
use eventpublishing::published_in;
use eventsourcing::{AggregateId, EventStore, InMemoryEventStore, Version};
use inbox::InMemoryInbox;
use limits::{InMemoryThrottles, RateLimit, RateLimiter};
use mailing::{FakeMailbox, Mailer};
use messaging::{FakePublisher, Listener, Message, RoutingKey};
use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
use notifications_contract::{NOTED, NoticeEventDTO};
use notifications_core::{
    AccountParts, InMemoryAccountPeople, KIND, NoticeEvent, NoticeId, NoticeMailing,
    NotificationsCore,
};
use notifications_core::{InMemoryKnownProjects, ProjectParts};
use notifications_wiring::Ports;
use outbox::{InMemoryOutbox, Outbox};
use rebuilds_support::InMemoryRebuildRuns;
use serde_json::Value;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use wiring::{Context, Messaging, Secrets};

pub const ORIGIN: &str = "https://weaveling.example";

const REBUILDING: &str = "rebuild-notification-lists";

/// The feature as the instance wires it, in memory: its core, every listener it is wired with,
/// its notices' events, its list of notices, the rebuilds of its lists and the chore that carries them out,
/// what it published and still keeps, and the mail it sent.
pub struct Wired {
    pub notifications: NotificationsCore,
    pub listeners: Vec<Arc<dyn Listener>>,
    pub store: Arc<InMemoryEventStore<NoticeEvent>>,
    pub catalog: Arc<InMemoryNoticeCatalog>,
    pub rebuilds: Arc<InMemoryRebuildRuns>,
    pub rebuilding: Arc<dyn Chore>,
    pub outbox: Arc<InMemoryOutbox>,
    pub published: Arc<FakePublisher>,
    pub mailbox: Arc<FakeMailbox>,
    pub clock: Arc<FixedClock>,
}

/// The feature wired to mail notices into a mailbox.
pub async fn a_workbench() -> Wired {
    a_workbench_with(true).await
}

/// The feature wired on an instance that mails nothing, so every notice by mail is not delivered.
pub async fn a_workbench_mailing_nothing() -> Wired {
    a_workbench_with(false).await
}

async fn a_workbench_with(mailing: bool) -> Wired {
    let mailbox = Arc::new(FakeMailbox::default());
    let mailer: Arc<dyn Mailer> = mailbox.clone();

    a_workbench_through(mailing.then_some(mailer), mailbox).await
}

/// The feature wired to mail notices through the mailer given, the mailbox kept to look into.
pub async fn a_workbench_mailing_through(mailer: Arc<dyn Mailer>) -> Wired {
    a_workbench_through(Some(mailer), Arc::new(FakeMailbox::default())).await
}

async fn a_workbench_through(mailer: Option<Arc<dyn Mailer>>, mailbox: Arc<FakeMailbox>) -> Wired {
    let tombstones = InMemoryTombstones::new();
    let clock = Arc::new(FixedClock::new(clock::at(1_700_000_000)));
    let published = Arc::new(FakePublisher::default());
    let context = Context {
        clock: clock.clone(),
        messaging: Messaging::in_process(published.clone()),
        with_accounts: true,
        secrets: Secrets::drawn(),
    };
    let outbox = Arc::new(InMemoryOutbox::new(published.clone(), clock.clone()));
    let store = Arc::new(InMemoryEventStore::enqueuing_to(
        outbox.clone(),
        notifications_messaging::message_for,
    ));
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let catalog = Arc::new(InMemoryNoticeCatalog::new(tombstones.clone()));
    let rebuilds = Arc::new(InMemoryRebuildRuns::new());
    let ports = Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        events: store.clone(),
        settings: Arc::new(InMemoryEventStore::new()),
        transactions: Arc::new(InMemoryTransactions::new()),
        accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
        projects: ProjectParts::of(projects.clone()),
        catalog: catalog.clone(),
        blocks: Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
        tombstones: Arc::new(tombstones.clone()),
        inbox: Arc::new(InMemoryInbox::new(clock.clone())),
        outbox: outbox.clone(),
        rebuilds: rebuilds.clone(),
        mailing: mailer.map(|mailer| {
            NoticeMailing::through(
                mailer,
                ORIGIN,
                RateLimiter::new(
                    "mail",
                    RateLimit::hourly(100),
                    Arc::new(InMemoryThrottles::default()),
                ),
            )
        }),
    };

    let wired = notifications_wiring::wire(&ports, &context)
        .await
        .expect("the feature should be wired");
    let rebuilding = wired
        .chores
        .iter()
        .find(|chore| chore.named() == REBUILDING)
        .cloned()
        .expect("the feature should wire the rebuild of its lists");

    Wired {
        notifications: notifications_wiring::core(&ports, &context),
        listeners: wired.listeners,
        store,
        catalog,
        rebuilds,
        rebuilding,
        outbox,
        published,
        mailbox,
        clock,
    }
}

/// A message as another feature publishes it about one of its aggregates, at a version, with a context.
pub fn a_message(routing: &str, aggregate: (&str, &str), version: u64, told: Value) -> Message {
    let (kind, id) = aggregate;
    let mut published = told;
    published["aggregate"] = serde_json::json!({ "id": id, "kind": kind, "version": version });
    published["agent"] = serde_json::json!({ "kind": "system" });
    published["occurred_at"] = serde_json::json!("2023-11-14T22:13:20Z");

    Message::opening(
        RoutingKey::parse(routing).expect("a declared key"),
        published,
        OffsetDateTime::UNIX_EPOCH,
    )
}

impl Wired {
    /// Hands a message to every listener the feature is wired with that hears it.
    pub async fn hearing(&self, message: &Message) {
        for listener in &self.listeners {
            if listener.hears(&message.routing) {
                listener
                    .handle(message)
                    .await
                    .expect("the message is taken in");
            }
        }
    }

    /// Hands a message to the one listener of the feature named so.
    pub async fn hearing_by(&self, listener: &str, message: &Message) {
        self.listeners
            .iter()
            .find(|wired| wired.named().as_str() == listener)
            .expect("the feature is wired with the listener")
            .handle(message)
            .await
            .expect("the message is taken in");
    }

    /// Publishes what the feature put in its outbox, without handing it to anyone.
    pub async fn published_messages(&self) -> Vec<Message> {
        self.outbox
            .deliver(100)
            .await
            .expect("an outbox in memory always delivers");

        self.published.heard()
    }

    /// Hands what the feature published to its own listeners until it publishes nothing more,
    /// as the instance does.
    pub async fn settled(&self) {
        let mut handed = 0;
        loop {
            let published = self.published_messages().await;
            if published.len() == handed {
                return;
            }
            for message in &published[handed..] {
                self.hearing(message).await;
            }
            handed = published.len();
        }
    }

    /// The notices noted, as published, oldest first.
    pub async fn noted(&self) -> Vec<NoticeId> {
        self.published_messages()
            .await
            .iter()
            .filter(|message| message.routing.to_string() == NOTED)
            .map(|message| {
                published_in::<NoticeEventDTO>(message)
                    .expect("a noted notice is published whole")
                    .aggregate
                    .id
                    .parse()
                    .expect("a notice's id")
            })
            .collect()
    }

    /// Whether a notice's events are kept.
    pub async fn keeps_events_of(&self, notice: &NoticeId) -> bool {
        !self
            .store
            .read_from(None, &AggregateId::from(notice), KIND, Version::ZERO)
            .await
            .expect("reading should succeed")
            .is_empty()
    }

    /// How many messages telling that a notice was noted the outbox still keeps, once they were published.
    pub fn kept_noted(&self) -> usize {
        self.outbox
            .kept_published()
            .iter()
            .filter(|routing| routing.as_str() == NOTED)
            .count()
    }
}
