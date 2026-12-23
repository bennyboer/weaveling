use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use messaging::{
    Delivery, Listener, ListenerName, Message, NotHandled, Publisher, RoutingKey, Subscription,
};
use serde_json::json;
use test_harness::NatsFixture;
use thiserror::Error;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinHandle;

use crate::JetStream;

#[derive(Debug, Error)]
#[error("the projection had not landed")]
pub(crate) struct Lagging;

pub(crate) struct Hearing {
    name: &'static str,
    delivery: Delivery,
    subscriptions: Vec<&'static str>,
    pub(crate) refusals: AtomicUsize,
    pub(crate) begun: AtomicUsize,
    held: Option<Semaphore>,
    taking: Duration,
    heard: Mutex<Vec<Message>>,
    pub(crate) handed_together: Mutex<Vec<usize>>,
}

impl Hearing {
    pub(crate) fn of(name: &'static str, subscriptions: &[&'static str]) -> Self {
        Self {
            name,
            delivery: Delivery::Kept,
            subscriptions: subscriptions.to_vec(),
            refusals: AtomicUsize::new(0),
            begun: AtomicUsize::new(0),
            held: None,
            taking: Duration::ZERO,
            heard: Mutex::new(Vec::new()),
            handed_together: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn fleeting(mut self) -> Self {
        self.delivery = Delivery::Fleeting;
        self
    }

    pub(crate) fn refusing(mut self, times: usize) -> Self {
        self.refusals = AtomicUsize::new(times);
        self
    }

    pub(crate) fn held_up(mut self) -> Self {
        self.held = Some(Semaphore::new(0));
        self
    }

    pub(crate) fn taking(mut self, taking: Duration) -> Self {
        self.taking = taking;
        self
    }

    pub(crate) fn let_go(&self) {
        self.held
            .as_ref()
            .expect("only a listener held up is let go")
            .add_permits(1_000);
    }

    pub(crate) fn heard(&self) -> Vec<Message> {
        self.heard.lock().expect("lock poisoned").clone()
    }

    pub(crate) fn heard_routings(&self) -> Vec<String> {
        self.heard()
            .iter()
            .map(|message| message.routing.to_string())
            .collect()
    }
}

#[async_trait]
impl Listener for Hearing {
    fn named(&self) -> ListenerName {
        ListenerName::parse(self.name).expect("a plain name is fine")
    }

    fn delivery(&self) -> Delivery {
        self.delivery
    }

    fn listens_to(&self) -> Vec<Subscription> {
        self.subscriptions
            .iter()
            .map(|pattern| Subscription::parse(pattern).expect("a plain pattern is fine"))
            .collect()
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        self.begun.fetch_add(1, Ordering::SeqCst);
        if let Some(held) = &self.held {
            let _let_go = held.acquire().await.expect("the hold is never closed");
        }
        tokio::time::sleep(self.taking).await;
        if self.refusals.load(Ordering::SeqCst) > 0 {
            self.refusals.fetch_sub(1, Ordering::SeqCst);

            return Err(NotHandled::because(
                self.named(),
                message.routing.clone(),
                Lagging,
            ));
        }
        self.heard
            .lock()
            .expect("lock poisoned")
            .push(message.clone());

        Ok(())
    }

    async fn handle_all(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
        self.handed_together
            .lock()
            .expect("lock poisoned")
            .push(messages.len());
        let mut answered = Vec::with_capacity(messages.len());
        for message in messages {
            answered.push(self.handle(message).await);
        }

        answered
    }
}

pub(crate) struct Bench {
    pub(crate) fixture: NatsFixture,
    pub(crate) jetstream: JetStream,
}

pub(crate) async fn a_bench() -> Bench {
    let fixture = NatsFixture::setup().await;
    let jetstream = JetStream::connect(&fixture.address(), fixture.root())
        .await
        .expect("the test's NATS should be reachable");
    jetstream
        .declare()
        .await
        .expect("an empty server takes the stream");

    Bench { fixture, jetstream }
}

pub(crate) struct Running {
    pub(crate) stopping: watch::Sender<bool>,
    pub(crate) running: JoinHandle<()>,
}

impl Running {
    pub(crate) async fn stopped(self) {
        let _ = self.stopping.send(true);
        tokio::time::timeout(Duration::from_secs(10), self.running)
            .await
            .expect("stopping should not take long")
            .expect("hearing should not panic");
    }
}

pub(crate) fn a_message(routing: &str) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a plain key parses"),
        json!({ "routing": routing }),
        clock::at(1_000),
    )
}

pub(crate) async fn published(bench: &Bench, message: Message) {
    bench
        .jetstream
        .publisher()
        .publish(message)
        .await
        .expect("publishing should succeed");
}

pub(crate) async fn until(reached: impl Fn() -> bool) -> bool {
    for _ in 0..1_000 {
        if reached() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    reached()
}

/// Runs `hearing` until the `Running` it returns is stopped.
pub(crate) fn started<F>(hearing: impl FnOnce(watch::Receiver<bool>) -> F) -> Running
where
    F: Future<Output = ()> + Send + 'static,
{
    let (stopping, stopped) = watch::channel(false);

    Running {
        stopping,
        running: tokio::spawn(hearing(stopped)),
    }
}
