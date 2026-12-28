use std::collections::HashMap;
use std::fmt::{self, Display, Formatter};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum_test::{TestServer, WsMessage};
use clock::SystemClock;
use futures_util::StreamExt;
use mailing::LoggingMailer;
use outbox::Cadence;
use scenes_core::FRAGMENT;
use scenes_sync::{Envelope, Message};
use serde_json::{Value, json};
use test_harness::NatsFixture;
use tokio::task::JoinHandle;
use weaveling_instance::{
    Accounts, Adapters, AssetSettings, InstanceLimits, MailLimit, Messages, Relays, Secrets,
    Storage,
};
use yrs::{
    Doc, ReadTxn, StateVector, Text, Transact, XmlElementPrelim, XmlFragment, XmlTextPrelim,
    XmlTextRef,
};

pub const WEAVELING_LOAD_WRITERS: &str = "WEAVELING_LOAD_WRITERS";
pub const WEAVELING_LOAD_SECONDS: &str = "WEAVELING_LOAD_SECONDS";
pub const WEAVELING_LOAD_KEYSTROKE_MS: &str = "WEAVELING_LOAD_KEYSTROKE_MS";
pub const WEAVELING_LOAD_SCENE_BYTES: &str = "WEAVELING_LOAD_SCENE_BYTES";
pub const WEAVELING_LOAD_CONSUMERS: &str = "WEAVELING_LOAD_CONSUMERS";

/// The writers the ROADMAP's estimate was made for.
const ESTIMATED_FOR: f64 = 5_000.0;

/// How long the listeners may take to catch up once the writers stop.
pub const CATCHING_UP_AT_MOST: Duration = Duration::from_secs(60);

/// How long nothing is published before the server counts as done with what was typed.
/// Longer than a scene waits between two tellings.
const QUIET_FOR: Duration = Duration::from_secs(3);

/// How many writers type, for how long, how fast, and into scenes how long.
/// Read from the environment, so a run by hand can try other numbers.
#[derive(Debug, Clone, Copy)]
pub struct Load {
    pub writers: usize,
    pub typing_for: Duration,
    pub keystroke_every: Duration,
    pub scene_bytes: usize,
    pub consumers_for_each_listener: usize,
}

impl Load {
    pub fn from_environment() -> Self {
        Self {
            writers: read(WEAVELING_LOAD_WRITERS, 100),
            typing_for: Duration::from_secs(read(WEAVELING_LOAD_SECONDS, 30)),
            keystroke_every: Duration::from_millis(read(WEAVELING_LOAD_KEYSTROKE_MS, 300)),
            scene_bytes: read(WEAVELING_LOAD_SCENE_BYTES, 8_000),
            consumers_for_each_listener: read(
                WEAVELING_LOAD_CONSUMERS,
                messaging::CONSUMERS_FOR_EACH_LISTENER,
            ),
        }
    }
}

fn read<T: std::str::FromStr>(variable: &str, usual: T) -> T {
    std::env::var(variable)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(usual)
}

/// An instance served over HTTP, as the client reaches it, with its relays and listeners running.
pub struct Served {
    pub server: Arc<TestServer>,
    relays: Relays,
}

impl Served {
    pub async fn on(load: Load, storage: Storage, messages: Messages) -> Self {
        let adapters = Adapters::keeping_assets(
            storage,
            messages.carried(),
            Accounts::Off,
            Arc::new(LoggingMailer),
            None,
            MailLimit::default(),
            InstanceLimits::default(),
            AssetSettings::default().keeping(Accounts::Off),
            Secrets::drawn(),
            Arc::new(SystemClock),
        )
        .await
        .expect("every feature's schema should lay down");
        let consuming = messages
            .consuming(&adapters)
            .with_consumers_for_each_listener(load.consumers_for_each_listener);
        let outboxes = adapters.outboxes();
        let server = TestServer::builder()
            .http_transport()
            .build(weaveling_instance::app(adapters));
        let consumers = consuming
            .ready()
            .await
            .expect("the listeners should be ready to hear");
        let relays = Relays::started(
            outboxes,
            |stopped| consumers.run(stopped),
            Cadence::default(),
        );

        Self {
            server: Arc::new(server),
            relays,
        }
    }

    /// A project with as many scenes as asked for, once the scenes have heard of the project.
    pub async fn scenes(&self, count: usize) -> Vec<String> {
        let started: Value = self
            .server
            .post("/api/projects")
            .json(&json!({ "name": "Under load" }))
            .await
            .json();
        let project = started["id"]
            .as_str()
            .expect("a project has an id")
            .to_owned();
        let mut scenes = Vec::with_capacity(count);
        while scenes.len() < count {
            let answer = self
                .server
                .post("/api/scenes")
                .json(&json!({ "project": project }))
                .await;
            if answer.status_code() == StatusCode::CREATED {
                let made: Value = answer.json();
                scenes.push(made["id"].as_str().expect("a scene has an id").to_owned());
            } else {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        scenes
    }

    pub async fn end(self) {
        self.relays.stop().await;
    }
}

/// Each writer joins its scene on the editing socket, fills it, then types one letter a keystroke until the time is up.
/// Answers how many keystrokes were sent in all.
pub async fn typed(load: Load, served: &Served, scenes: Vec<String>) -> u64 {
    let writers: Vec<JoinHandle<u64>> = scenes
        .into_iter()
        .map(|scene| tokio::spawn(writing(load, served.server.clone(), scene)))
        .collect();
    let mut keystrokes = 0;
    for writer in writers {
        keystrokes += writer.await.expect("a writer should not panic");
    }

    keystrokes
}

async fn writing(load: Load, server: Arc<TestServer>, scene: String) -> u64 {
    let mut socket = server
        .get_websocket("/api/scenes/sync")
        .await
        .into_websocket()
        .await;
    socket
        .send_message(WsMessage::Binary(
            Envelope::Join(scene.clone()).encode().into(),
        ))
        .await;
    let doc = Doc::new();
    let text = filled(&doc, load.scene_bytes);
    let mut known = StateVector::default();
    let mut keystrokes = 0;
    let until = Instant::now() + load.typing_for;
    while Instant::now() < until {
        let update = {
            let txn = doc.transact();
            let update = txn.encode_diff_v1(&known);
            known = txn.state_vector();
            update
        };
        let carried = Envelope::Carry {
            scene: scene.clone(),
            frame: Message::JustHappened(update).encode(),
        };
        socket
            .send_message(WsMessage::Binary(carried.encode().into()))
            .await;
        let pause = tokio::time::sleep(load.keystroke_every);
        tokio::pin!(pause);
        loop {
            tokio::select! {
                () = &mut pause => break,
                _ = socket.receive_message() => {}
            }
        }
        {
            let mut txn = doc.transact_mut();
            let at = text.len(&txn);
            text.insert(&mut txn, at, "a");
        }
        keystrokes += 1;
    }

    keystrokes
}

fn filled(doc: &Doc, bytes: usize) -> XmlTextRef {
    let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
    let mut txn = doc.transact_mut();
    let paragraph = fragment.insert(&mut txn, 0, XmlElementPrelim::empty("paragraph"));
    let words = "the quick brown fox jumps over the lazy dog ".repeat(bytes / 44 + 1);

    paragraph.insert(&mut txn, 0, XmlTextPrelim::new(&words[..bytes]))
}

#[derive(Debug, Default)]
struct Heard {
    messages: u64,
    bytes: u64,
    by_routing: HashMap<String, (u64, u64)>,
    last_at: Option<Instant>,
}

impl Heard {
    fn heard(&mut self, routing: String, bytes: usize) {
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.messages += 1;
        self.bytes += bytes;
        self.last_at = Some(Instant::now());
        let each = self.by_routing.entry(routing).or_default();
        each.0 += 1;
        each.1 += bytes;
    }
}

/// Listens beside the stream: counts what is published onto it and what is broadcast,
/// and samples how much the listeners' consumers still hold.
pub struct Tap {
    published: Arc<Mutex<Heard>>,
    broadcast: Arc<Mutex<Heard>>,
    held_most: Arc<Mutex<Held>>,
    listening: Vec<JoinHandle<()>>,
    began: Instant,
    delivered_before: u64,
    sequence_before: u64,
}

impl Tap {
    pub async fn on(nats: &NatsFixture) -> Self {
        let client = nats.context().client();
        let root = nats.root().to_owned();
        let published = Arc::new(Mutex::new(Heard::default()));
        let broadcast = Arc::new(Mutex::new(Heard::default()));
        let held_most = Arc::new(Mutex::new(Held::default()));
        let mut listening = Vec::new();
        for (subject, into) in [
            (format!("{root}.>"), published.clone()),
            (format!("broadcast.{root}.>"), broadcast.clone()),
        ] {
            let mut heard = client
                .subscribe(subject.clone())
                .await
                .expect("the tap should subscribe");
            let prefix = subject.trim_end_matches('>').to_owned();
            listening.push(tokio::spawn(async move {
                while let Some(message) = heard.next().await {
                    let routing = message
                        .subject
                        .as_str()
                        .trim_start_matches(&prefix)
                        .to_owned();
                    into.lock()
                        .expect("nothing panics holding it")
                        .heard(routing, message.payload.len());
                }
            }));
        }
        client.flush().await.expect("the tap should be subscribed");
        let sampled = held_most.clone();
        let context = nats.context().clone();
        let stream = root.clone();
        listening.push(tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if let Ok((held, _)) = held_and_delivered(&context, &stream).await {
                    let mut most = sampled.lock().expect("nothing panics holding it");
                    if held.all >= most.all {
                        *most = held;
                    }
                }
            }
        }));
        let delivered_before = held_and_delivered(nats.context(), &root)
            .await
            .map(|(_, delivered)| delivered)
            .unwrap_or(0);

        let sequence_before = last_sequence(nats.context(), &root).await;

        Self {
            published,
            broadcast,
            held_most,
            listening,
            began: Instant::now(),
            delivered_before,
            sequence_before,
        }
    }

    /// Once the writers stopped: waits for the listeners to take what they hold, then tells what was heard.
    pub async fn report(self, load: Load, keystrokes: u64, nats: &NatsFixture) -> Report {
        let stopped_typing = Instant::now();
        let typed_for = stopped_typing - self.began;
        let last_published = loop {
            let last = self
                .published
                .lock()
                .expect("nothing panics holding it")
                .last_at
                .unwrap_or(stopped_typing);
            if last.elapsed() >= QUIET_FOR {
                break last;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let mut caught_up_after = None;
        while last_published.elapsed() < CATCHING_UP_AT_MOST {
            if let Ok((Held { all: 0, .. }, _)) =
                held_and_delivered(nats.context(), nats.root()).await
            {
                caught_up_after = Some(last_published.elapsed());
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let delivered = held_and_delivered(nats.context(), nats.root())
            .await
            .map(|(_, delivered)| delivered)
            .unwrap_or(0)
            - self.delivered_before;
        let stored = last_sequence(nats.context(), nats.root()).await - self.sequence_before;
        for listening in &self.listening {
            listening.abort();
        }
        let taken = |heard: &Arc<Mutex<Heard>>| {
            std::mem::take(&mut *heard.lock().expect("nothing panics holding it"))
        };

        Report {
            load,
            keystrokes,
            typed_for,
            busy_for: last_published.max(stopped_typing) - self.began,
            published: taken(&self.published),
            stored,
            broadcast: taken(&self.broadcast),
            delivered,
            held_most: std::mem::take(
                &mut *self.held_most.lock().expect("nothing panics holding it"),
            ),
            caught_up_after,
        }
    }
}

async fn last_sequence(context: &async_nats::jetstream::Context, stream: &str) -> u64 {
    match context.get_stream(stream).await {
        Ok(mut stream) => stream
            .info()
            .await
            .map_or(0, |info| info.state.last_sequence),
        Err(_) => 0,
    }
}

/// How many messages the listeners' consumers hold, in all and the listeners holding the most.
#[derive(Debug, Default)]
struct Held {
    all: u64,
    fullest: Vec<(String, u64)>,
}

async fn held_and_delivered(
    context: &async_nats::jetstream::Context,
    stream: &str,
) -> Result<(Held, u64), async_nats::Error> {
    let stream = context.get_stream(stream).await?;
    let mut consumers = stream.consumers();
    let mut held = Held::default();
    let mut delivered = 0;
    while let Some(consumer) = consumers.next().await {
        let consumer = consumer?;
        let holding = consumer.num_pending + u64::try_from(consumer.num_ack_pending).unwrap_or(0);
        held.all += holding;
        if holding > 0 {
            held.fullest.push((consumer.name, holding));
        }
        delivered += consumer.delivered.consumer_sequence;
    }
    held.fullest
        .sort_by_key(|(_, holding)| std::cmp::Reverse(*holding));
    held.fullest.truncate(5);

    Ok((held, delivered))
}

/// What a run of the load test heard, a second and scaled to the writers the ROADMAP estimated for.
pub struct Report {
    load: Load,
    keystrokes: u64,
    typed_for: Duration,
    busy_for: Duration,
    published: Heard,
    stored: u64,
    broadcast: Heard,
    delivered: u64,
    held_most: Held,
    pub caught_up_after: Option<Duration>,
}

impl Display for Report {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let seconds = self.busy_for.as_secs_f64();
        let typed = self.typed_for.as_secs_f64();
        let writers = self.load.writers as f64;
        let scaled = ESTIMATED_FOR / writers;
        let per_second = |count: u64| count as f64 / seconds;
        let megabytes = |bytes: u64| bytes as f64 / seconds / 1_000_000.0;
        writeln!(
            f,
            "{} writers, a keystroke every {:?}, scenes of {} bytes, {} consumers a listener, typing for {:.1} s: {} keystrokes",
            self.load.writers,
            self.load.keystroke_every,
            self.load.scene_bytes,
            self.load.consumers_for_each_listener,
            typed,
            self.keystrokes
        )?;
        writeln!(
            f,
            "{:<28}{:>14}{:>14}{:>18}{:>18}",
            "", "a second", "MB a second", "for 5,000 a s", "MB for 5,000"
        )?;
        for (named, count, bytes) in [
            (
                "published onto the stream",
                self.published.messages,
                self.published.bytes,
            ),
            ("stored, the same once", self.stored, 0),
            ("delivered to listeners", self.delivered, 0),
            ("broadcast", self.broadcast.messages, self.broadcast.bytes),
        ] {
            writeln!(
                f,
                "{named:<28}{:>14.0}{:>14.2}{:>18.0}{:>18.1}",
                per_second(count),
                megabytes(bytes),
                per_second(count) * scaled,
                megabytes(bytes) * scaled
            )?;
        }
        let mut routings: Vec<_> = self.published.by_routing.iter().collect();
        routings.sort_by_key(|(_, (_, bytes))| std::cmp::Reverse(*bytes));
        for (routing, (count, bytes)) in routings.into_iter().take(8) {
            writeln!(
                f,
                "  {routing:<26}{:>14.0}{:>14.2}{:>18.0}{:>18.1}",
                per_second(*count),
                megabytes(*bytes),
                per_second(*count) * scaled,
                megabytes(*bytes) * scaled
            )?;
        }
        writeln!(
            f,
            "the server published what was typed until {:.1?} after the writers stopped; the rates are over those {:.1} s",
            self.busy_for.saturating_sub(self.typed_for),
            seconds
        )?;
        writeln!(
            f,
            "the listeners held {} messages at most",
            self.held_most.all
        )?;
        for (listener, holding) in &self.held_most.fullest {
            writeln!(f, "  {listener:<26}{holding:>14}")?;
        }
        match self.caught_up_after {
            Some(after) => write!(f, "they caught up {after:.1?} after the last publish"),
            None => write!(
                f,
                "they had not caught up {CATCHING_UP_AT_MOST:?} after the last publish"
            ),
        }
    }
}
