use std::collections::HashMap;
use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use axum::Extension;
use axum::http::StatusCode;
use axum_test::{TestServer, TestWebSocket, WsMessage};
use clock::SystemClock;
use futures_util::StreamExt;
use mailing::LoggingMailer;
use outbox::Cadence;
use scenes_core::FRAGMENT;
use scenes_sync::{Envelope, Message};
use serde_json::{Value, json};
use socket_ends::Shutdown;
use sqlx::PgPool;
use test_harness::NatsFixture;
use tokio::runtime::Runtime;
use weaveling_instance::{
    Accounts, Adapters, AssetSettings, Chore, ChoreLeases, Chores, InstanceLimits, LeasedChores,
    MailLimit, Relays, Secrets, Settling, Storage, Transport, Unprepared,
};
use wiring::Databases;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Doc, GetString, ReadTxn, StateVector, Transact, Update, XmlElementPrelim, XmlFragment,
    XmlTextPrelim,
};

use crate::journeys::{Backend, DATABASES, until};
use crate::postgres::OnPostgres;

/// How long NATS waits for an ack before it hands a message to another instance.
/// Short, so that what a crashed instance held is handed on within a test.
const ACK_WAIT: Duration = Duration::from_secs(2);

/// How long a sockets of an instance stopping are given to close.
const SOCKETS_GIVEN_TO_CLOSE: Duration = Duration::from_secs(5);

/// How long a writer waits for what it expects to read.
const READING_AT_MOST: Duration = Duration::from_secs(10);

const TALLYING: &str = "tally-the-instances";

/// Instances of the service side by side, on the same PostgreSQL schemas and the same NATS stream,
/// each given the same secrets, as a deployment behind one address runs them.
struct Fleet {
    backend: OnPostgres,
    nats: NatsFixture,
    secrets: Secrets,
    tally_every: Duration,
}

/// One instance, run on a runtime of its own with pools and a NATS connection of its own,
/// so that dropping the runtime ends all it did at once, as a crash would.
struct Instance {
    server: TestServer,
    tallied: Arc<AtomicU64>,
    running: Option<Running>,
    runtime: Option<Runtime>,
}

struct Running {
    relays: Relays,
    chores: Chores,
    settling: Vec<Arc<dyn Settling>>,
    shutdown: Shutdown,
}

/// A pool of the instance's own on each schema of the fixture.
struct PoolsOfItsOwn(Arc<HashMap<&'static str, PgPool>>);

#[async_trait]
impl Databases for PoolsOfItsOwn {
    async fn ready(&self, feature: &str) -> Result<PgPool, Unprepared> {
        self.0
            .get(feature)
            .cloned()
            .ok_or_else(|| Unprepared::Unreachable {
                database: feature.to_owned(),
                why: "the fleet made no schema for it".to_owned(),
            })
    }

    fn connections_each(&self) -> u32 {
        self.0
            .values()
            .map(|pool| pool.options().get_max_connections())
            .min()
            .unwrap_or(1)
    }
}

/// A chore that counts how often its instance carried it out.
struct Tally {
    every: Duration,
    tallied: Arc<AtomicU64>,
}

#[async_trait]
impl Chore for Tally {
    fn named(&self) -> &'static str {
        TALLYING
    }

    fn every(&self) -> Duration {
        self.every
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        self.tallied.fetch_add(1, Ordering::AcqRel);

        Ok(1)
    }
}

impl Fleet {
    async fn of(count: usize, tally_every: Duration) -> (Self, Vec<Instance>) {
        let fleet = Self {
            backend: OnPostgres::setup().await,
            nats: NatsFixture::setup().await,
            secrets: Secrets::drawn(),
            tally_every,
        };
        let mut instances = Vec::with_capacity(count);
        for _ in 0..count {
            instances.push(fleet.another().await);
        }

        (fleet, instances)
    }

    /// One more instance, started as the service starts.
    async fn another(&self) -> Instance {
        let schemas: Vec<(&'static str, String)> = DATABASES
            .iter()
            .map(|database| (*database, self.backend.fixture.schema_of(database)))
            .collect();
        let transport = Transport::Nats {
            address: self.nats.address(),
            root: self.nats.root().to_owned(),
            max_bytes: jetstream::MAX_BYTES,
        };
        let secrets = self.secrets.clone();
        let tallied = Arc::new(AtomicU64::new(0));
        let tally = Tally {
            every: self.tally_every,
            tallied: tallied.clone(),
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("an instance's runtime should build");
        let (server, running) = runtime
            .spawn(async move {
                let mut pools = HashMap::new();
                for (database, schema) in schemas {
                    pools.insert(database, test_harness::connect_to(&schema).await);
                }
                let messages = transport
                    .connected()
                    .await
                    .expect("the fleet's NATS takes the stream");
                let adapters = Adapters::keeping_assets(
                    Storage::Postgres(Arc::new(PoolsOfItsOwn(Arc::new(pools)))),
                    messages.carried(),
                    Accounts::Off,
                    Arc::new(LoggingMailer),
                    None,
                    MailLimit::default(),
                    InstanceLimits::default(),
                    AssetSettings::default().keeping(Accounts::Off),
                    secrets,
                    Arc::new(SystemClock),
                )
                .await
                .expect("every feature's schema should lay down");
                let leases: Arc<dyn ChoreLeases> = adapters
                    .chores()
                    .first()
                    .expect("the service has chores")
                    .leases
                    .clone();
                let consuming = messages.consuming(&adapters).acking_within(ACK_WAIT);
                let outboxes = adapters.outboxes();
                let settling = adapters.settling();
                let shutdown = Shutdown::new();
                let server = TestServer::builder()
                    .http_transport()
                    .build(weaveling_instance::app(adapters).layer(Extension(shutdown.clone())));
                let consumers = consuming
                    .ready()
                    .await
                    .expect("the fleet's NATS takes the consumers");
                let relays = Relays::started(
                    outboxes,
                    |stopped| consumers.run(stopped),
                    Cadence {
                        deliver_every: Duration::from_millis(10),
                        ..Cadence::default()
                    },
                );
                let chores = Chores::started(
                    vec![LeasedChores {
                        leases,
                        chores: vec![Arc::new(tally)],
                    }],
                    Arc::new(SystemClock),
                );

                (
                    server,
                    Running {
                        relays,
                        chores,
                        settling,
                        shutdown,
                    },
                )
            })
            .await
            .expect("an instance should start");

        Instance {
            server,
            tallied,
            running: Some(running),
            runtime: Some(runtime),
        }
    }

    /// How many durable consumers the stream has, each handing a message to one instance.
    async fn consumers(&self) -> usize {
        let stream = self
            .nats
            .context()
            .get_stream(self.nats.root())
            .await
            .expect("the fleet's stream should be declared");

        stream.consumers().count().await
    }

    /// Whether some consumer of the stream handed out a message not acked yet.
    async fn something_is_held(&self) -> bool {
        let stream = self
            .nats
            .context()
            .get_stream(self.nats.root())
            .await
            .expect("the fleet's stream should be declared");
        let mut consumers = stream.consumers();
        while let Some(consumer) = consumers.next().await {
            if consumer.is_ok_and(|consumer| consumer.num_ack_pending > 0) {
                return true;
            }
        }

        false
    }

    async fn end(self, instances: Vec<Instance>) {
        for instance in instances {
            instance.stop().await;
        }
        self.backend.cleanup().await;
        self.nats.cleanup().await;
    }
}

impl Instance {
    /// Ends at once, settling nothing and closing nothing, as a crash would.
    fn crash(mut self) {
        self.running = None;
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }

    /// Stops as the service stops: its sockets told to close, its chores stopped,
    /// what it holds in memory settled, and its relays stopped.
    async fn stop(mut self) {
        let (Some(running), Some(runtime)) = (self.running.take(), self.runtime.take()) else {
            return;
        };
        runtime
            .spawn(async move {
                running.shutdown.close();
                let _ =
                    tokio::time::timeout(SOCKETS_GIVEN_TO_CLOSE, running.shutdown.drained()).await;
                running.chores.stop().await;
                for settled in running.settling {
                    settled.settle().await;
                }
                running.relays.stop().await;
            })
            .await
            .expect("an instance should stop");
        runtime.shutdown_background();
    }

    fn tallied(&self) -> u64 {
        self.tallied.load(Ordering::Acquire)
    }

    async fn project(&self, named: &str) -> String {
        let started: Value = self
            .server
            .post("/api/projects")
            .json(&json!({ "name": named }))
            .await
            .json();

        started["id"]
            .as_str()
            .expect("a project has an id")
            .to_owned()
    }

    /// Posts until it is answered as created, as a feature answers not found until it heard of the project.
    async fn created(&self, path: &str, body: Value) -> Value {
        for _ in 0..1_000 {
            let answer = self.server.post(path).json(&body).await;
            if answer.status_code() == StatusCode::CREATED {
                return answer.json();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        panic!("{path} should create in time");
    }

    async fn scene(&self, project: &str) -> String {
        self.created("/api/scenes", json!({ "project": project }))
            .await["id"]
            .as_str()
            .expect("a scene has an id")
            .to_owned()
    }

    async fn idea(&self, project: &str, titled: &str) {
        self.created("/api/ideas", json!({ "project": project, "title": titled }))
            .await;
    }

    async fn lists_the_idea(&self, project: &str, titled: &str) -> bool {
        until(|| async {
            self.server
                .get(&format!("/api/ideas?project={project}"))
                .await
                .json::<Value>()["ideas"]
                .as_array()
                .is_some_and(|ideas| ideas.iter().any(|idea| idea["title"] == titled))
        })
        .await
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// A writer in a scene's editor, as the client is: it keeps its own copy of the scene,
/// and sends what the server is missing whenever the server asks.
struct Writer {
    scene: String,
    doc: Doc,
    socket: TestWebSocket,
}

impl Writer {
    async fn joins(instance: &Instance, scene: &str) -> Self {
        let mut writer = Self {
            scene: scene.to_owned(),
            doc: Doc::new(),
            socket: crate::instances::socket_on(instance).await,
        };
        writer.comes_in().await;

        writer
    }

    /// Joins the scene on another instance, with what it wrote so far.
    async fn rejoins(&mut self, instance: &Instance) {
        self.socket = crate::instances::socket_on(instance).await;
        self.comes_in().await;
    }

    async fn comes_in(&mut self) {
        self.sent(Envelope::Join(self.scene.clone())).await;
        let state_vector = self.doc.transact().state_vector().encode_v1();
        self.carried(Message::WhatDoYouHave(state_vector)).await;
    }

    async fn writes(&mut self, saying: &str) {
        let before = self.doc.transact().state_vector();
        {
            let fragment = self.doc.get_or_insert_xml_fragment(FRAGMENT);
            let mut txn = self.doc.transact_mut();
            let at = fragment.len(&txn);
            let paragraph = fragment.insert(&mut txn, at, XmlElementPrelim::empty("paragraph"));
            paragraph.insert(&mut txn, 0, XmlTextPrelim::new(saying));
        }
        let update = self.doc.transact().encode_diff_v1(&before);
        self.carried(Message::JustHappened(update)).await;
    }

    fn reads(&self, saying: &str) -> bool {
        let fragment = self.doc.get_or_insert_xml_fragment(FRAGMENT);

        fragment.get_string(&self.doc.transact()).contains(saying)
    }

    /// Hears the scene until its copy holds every saying, answering what the server asks.
    async fn until_it_reads(&mut self, sayings: &[&str]) {
        let read = tokio::time::timeout(READING_AT_MOST, async {
            while !sayings.iter().all(|saying| self.reads(saying)) {
                let WsMessage::Binary(bytes) = self.socket.receive_message().await else {
                    continue;
                };
                if let Ok(Envelope::Carry { frame, .. }) = Envelope::decode(&bytes) {
                    self.heard(frame).await;
                }
            }
        })
        .await;
        assert!(read.is_ok(), "the writer should read {sayings:?} in time");
    }

    async fn heard(&mut self, frame: Vec<u8>) {
        match Message::decode(&frame) {
            Ok(Message::WhatDoYouHave(state_vector)) => {
                let state_vector =
                    StateVector::decode_v1(&state_vector).expect("the server's state vector");
                let missed = self.doc.transact().encode_diff_v1(&state_vector);
                self.carried(Message::HereIsWhatYouMissed(missed)).await;
            }
            Ok(Message::HereIsWhatYouMissed(update) | Message::JustHappened(update)) => {
                let update = Update::decode_v1(&update).expect("the server's update");
                self.doc
                    .transact_mut()
                    .apply_update(update)
                    .expect("the server's update applies");
            }
            _ => {}
        }
    }

    async fn carried(&mut self, message: Message) {
        self.sent(Envelope::Carry {
            scene: self.scene.clone(),
            frame: message.encode(),
        })
        .await;
    }

    async fn sent(&mut self, envelope: Envelope) {
        self.socket
            .send_message(WsMessage::Binary(envelope.encode().into()))
            .await;
    }
}

async fn socket_on(instance: &Instance) -> TestWebSocket {
    instance
        .server
        .get_websocket("/api/scenes/sync")
        .await
        .into_websocket()
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_writer_writes_on_one_of_three_instances_reaches_the_writers_on_the_others() {
    // given: three instances, and a writer in one scene on each
    let (fleet, instances) = Fleet::of(3, Duration::from_secs(3_600)).await;
    let project = instances[0].project("Side by side").await;
    let scene = instances[0].scene(&project).await;
    let mut ada = Writer::joins(&instances[0], &scene).await;
    let mut bo = Writer::joins(&instances[1], &scene).await;
    let mut cy = Writer::joins(&instances[2], &scene).await;

    // when: the writer on the first instance writes
    ada.writes("Ada wrote this.").await;

    // then: the writers on the other two read it
    bo.until_it_reads(&["Ada wrote this."]).await;
    cy.until_it_reads(&["Ada wrote this."]).await;
    fleet.end(instances).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn three_instances_share_one_consumer_for_each_listener_and_list_what_one_was_told() {
    // given: one instance, and the consumers it declared
    let (fleet, mut instances) = Fleet::of(1, Duration::from_secs(3_600)).await;
    let declared_by_one = fleet.consumers().await;
    // and: two more beside it
    instances.push(fleet.another().await);
    instances.push(fleet.another().await);
    let project = instances[0].project("Heard once").await;

    // when: an idea is captured on the first instance
    instances[0].idea(&project, "A girl in a wood").await;

    // then: every instance lists it
    for instance in &instances {
        assert!(instance.lists_the_idea(&project, "A girl in a wood").await);
    }
    // and: the three share the consumers, so each message is handed to one of them
    assert_eq!(fleet.consumers().await, declared_by_one);
    fleet.end(instances).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chore_is_carried_out_by_one_of_three_instances_each_time_round() {
    // given: three instances, each running a chore due once an hour
    let (fleet, instances) = Fleet::of(3, Duration::from_secs(3_600)).await;

    // when: they have run for a while
    tokio::time::sleep(Duration::from_secs(1)).await;

    // then: one instance carried it out, once
    let tallied: Vec<u64> = instances.iter().map(Instance::tallied).collect();
    assert_eq!(tallied.iter().sum::<u64>(), 1, "carried out as {tallied:?}");
    fleet.end(instances).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_an_instance_held_when_it_crashed_is_handled_by_another() {
    // given: one instance up, which has heard of a project
    let (fleet, mut instances) = Fleet::of(1, Duration::from_secs(3_600)).await;
    let project = instances[0].project("Crashed").await;
    instances[0].idea(&project, "Heard before").await;
    assert!(instances[0].lists_the_idea(&project, "Heard before").await);
    // and: the catalog of ideas locked, so the next one is held while it is handled
    let ideas = test_harness::connect_to(&fleet.backend.fixture.schema_of("ideas")).await;
    let mut locked = ideas.begin().await.expect("a transaction should begin");
    sqlx::query("LOCK TABLE idea_summaries IN EXCLUSIVE MODE")
        .execute(&mut *locked)
        .await
        .expect("the catalog should lock");
    instances[0].idea(&project, "Held in a crash").await;
    assert!(until(|| fleet.something_is_held()).await);

    // when: the instance crashes while it holds the message
    instances.remove(0).crash();
    // and: two others are started, and the catalog let go
    instances.push(fleet.another().await);
    instances.push(fleet.another().await);
    locked.commit().await.expect("the lock should be let go");

    // then: another instance handles it once the wait for its ack ran out
    assert!(
        instances[0]
            .lists_the_idea(&project, "Held in a crash")
            .await
    );
    ideas.close().await;
    fleet.end(instances).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chore_goes_on_after_the_instance_that_carried_it_out_crashed() {
    // given: three instances, each running a chore due every two seconds
    let (fleet, mut instances) = Fleet::of(3, Duration::from_secs(2)).await;
    assert!(until(|| async { instances.iter().any(|instance| instance.tallied() > 0) }).await);

    // when: the instance that carried it out crashes
    let carrying = instances
        .iter()
        .position(|instance| instance.tallied() > 0)
        .expect("one instance carried it out");
    instances.remove(carrying).crash();

    // then: another instance carries it out once the lease ran out
    assert!(until(|| async { instances.iter().any(|instance| instance.tallied() > 0) }).await);
    fleet.end(instances).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_writer_whose_instance_crashed_writes_on_through_another_and_nothing_is_lost() {
    // given: three instances, and writers in one scene on the first two
    let (fleet, mut instances) = Fleet::of(3, Duration::from_secs(3_600)).await;
    let project = instances[0].project("Written through a crash").await;
    let scene = instances[0].scene(&project).await;
    let mut ada = Writer::joins(&instances[0], &scene).await;
    let mut bo = Writer::joins(&instances[1], &scene).await;
    ada.writes("Before the crash.").await;
    bo.until_it_reads(&["Before the crash."]).await;

    // when: the first instance crashes
    instances.remove(0).crash();
    // and: its writer comes back on another and writes on
    ada.rejoins(&instances[1]).await;
    ada.writes("After the crash.").await;

    // then: the other writer reads all of it
    bo.until_it_reads(&["Before the crash.", "After the crash."])
        .await;
    // and: a writer joining on the third instance reads all of it too
    let mut cy = Writer::joins(&instances[1], &scene).await;
    cy.until_it_reads(&["Before the crash.", "After the crash."])
        .await;
    fleet.end(instances).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_instance_swapped_for_a_new_one_leaves_its_writers_and_messages_to_the_others() {
    // given: three instances, and writers in one scene on the first two
    let (fleet, mut instances) = Fleet::of(3, Duration::from_secs(3_600)).await;
    let project = instances[0].project("Swapped").await;
    let scene = instances[0].scene(&project).await;
    let mut ada = Writer::joins(&instances[0], &scene).await;
    let mut bo = Writer::joins(&instances[1], &scene).await;

    // when: a new instance starts beside them
    instances.push(fleet.another().await);
    // and: the first writes and captures an idea just before its instance stops
    ada.writes("Just before the swap.").await;
    instances[0].idea(&project, "Swapped in").await;
    instances.remove(0).stop().await;
    // and: its writer comes back on the new instance and writes on
    ada.rejoins(&instances[2]).await;
    ada.writes("After the swap.").await;

    // then: the writers read all of it
    bo.until_it_reads(&["Just before the swap.", "After the swap."])
        .await;
    ada.until_it_reads(&["Just before the swap.", "After the swap."])
        .await;
    // and: the idea is listed on the new instance
    assert!(instances[2].lists_the_idea(&project, "Swapped in").await);
    fleet.end(instances).await;
}
