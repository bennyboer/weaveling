use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_nats::jetstream::AckKind;
use async_nats::jetstream::consumer::{AckPolicy, DeliverPolicy, PullConsumer, pull};
use clock::Clock;
use futures_util::StreamExt;
use messaging::{Delivery, Listener, Message, Publisher, REDELIVER};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::{JetStream, JetStreamError};

/// How long JetStream waits for a pulled message to be settled before it offers it again.
/// While a listener handles a message, the consumer tells JetStream every third of this wait
/// that the message is still in hand. So only an instance that stopped answering loses it.
pub const ACK_WAIT: Duration = Duration::from_secs(30);

/// How long a pulled message is kept in hand at most, its wait for room and its handling together.
/// After that the consumer stops telling JetStream that it is still in hand,
/// so a handler that hangs does not keep its message forever. JetStream offers it again
/// once `ACK_WAIT` ran out, while the hanging handling may still go on.
pub const IN_HAND_AT_MOST: Duration = Duration::from_secs(5 * 60);

/// Takes each listener's messages from its own durable consumer on the stream,
/// so one listener held up holds up no other, and two instances share each listener's messages.
/// A message is settled only once its listener answered: taken once handled,
/// offered again after `messaging::again_after` once refused, and given up on once the attempts ran out,
/// after `refusal.given-up` was published.
/// Fleeting listeners have no durable consumer.
pub struct JetStreamConsumer {
    jetstream: JetStream,
    listeners: Vec<Arc<dyn Listener>>,
    clock: Arc<dyn Clock>,
    attempts: i32,
    at_most: usize,
    for_each_listener: usize,
    handling: Arc<Semaphore>,
    ack_wait: Duration,
    look_every: Duration,
    in_hand_at_most: Duration,
}

/// What came of waiting for the next message of a listener.
enum Waited {
    One(Box<async_nats::jetstream::Message>),
    Nothing,
    /// The consumer could not be pulled from at all.
    Unpullable,
}

impl JetStreamConsumer {
    pub fn new(
        jetstream: JetStream,
        listeners: Vec<Arc<dyn Listener>>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            jetstream,
            listeners: listeners
                .into_iter()
                .filter(|listener| listener.delivery() == Delivery::Kept)
                .collect(),
            clock,
            attempts: messaging::ATTEMPTS,
            at_most: usize::try_from(messaging::AT_MOST).unwrap_or(1),
            for_each_listener: messaging::CONSUMERS_FOR_EACH_LISTENER,
            handling: Arc::new(Semaphore::new(messaging::HANDLED_AT_ONCE)),
            ack_wait: ACK_WAIT,
            look_every: messaging::LOOK_EVERY,
            in_hand_at_most: IN_HAND_AT_MOST,
        }
    }

    /// How many pull each listener's messages at once, at least one.
    /// With more than one, a listener may handle its messages out of the order they came in.
    pub fn with_consumers_for_each_listener(mut self, consumers: usize) -> Self {
        self.for_each_listener = consumers.max(1);
        self
    }

    /// How many messages all listeners together handle at once, at least one.
    pub fn handling_at_most_at_once(mut self, messages: usize) -> Self {
        self.handling = Arc::new(Semaphore::new(messages.max(1)));
        self
    }

    pub fn giving_up_after(mut self, attempts: i32) -> Self {
        self.attempts = attempts;
        self
    }

    /// How long JetStream waits for a pulled message to be settled before it offers it again.
    /// How long a pulled message is kept in hand at most before it is let go.
    pub fn letting_go_after(mut self, in_hand_at_most: Duration) -> Self {
        self.in_hand_at_most = in_hand_at_most;
        self
    }

    pub fn acking_within(mut self, ack_wait: Duration) -> Self {
        self.ack_wait = ack_wait;
        self
    }

    /// Declares a durable consumer for each listener, or brings the one there up to date.
    /// It hears what the listener's subscriptions hear, and `redeliver.<listener>`.
    /// JetStream never gives up on a message by itself: only the listener's own count of attempts does.
    /// Declared before anything is published, as the stream keeps only what some consumer hears.
    /// A durable consumer no listener is named after any more is removed,
    /// as it would keep every message it hears and never take one.
    /// While an instance still pulls from it, such as one of the version before during a deployment,
    /// it is left, and removed by a later start once nobody pulls from it.
    pub async fn declare(&self) -> Result<(), JetStreamError> {
        let stream = self
            .jetstream
            .context()
            .get_stream(self.jetstream.stream_name())
            .await
            .map_err(JetStreamError::undeclared)?;
        self.no_longer_declared_removed(&stream).await?;
        for listener in &self.listeners {
            self.declared_for(&stream, listener).await?;
        }

        Ok(())
    }

    /// Declares the durable consumer of one listener on the stream, or brings the one there up to date,
    /// and gives it back.
    async fn declared_for(
        &self,
        stream: &async_nats::jetstream::stream::Stream,
        listener: &Arc<dyn Listener>,
    ) -> Result<PullConsumer, JetStreamError> {
        let named = listener.named().to_string();
        let mut subjects = Vec::new();
        for subscription in listener.listens_to() {
            subjects.extend(self.jetstream.subjects_heard_by(&subscription)?);
        }
        subjects.push(format!(
            "{}.{REDELIVER}.{named}",
            self.jetstream.stream_name()
        ));

        stream
            .create_consumer(pull::Config {
                durable_name: Some(named),
                filter_subjects: crate::subjects::without_overlaps(subjects),
                deliver_policy: DeliverPolicy::All,
                ack_policy: AckPolicy::Explicit,
                ack_wait: self.ack_wait,
                max_deliver: -1,
                ..pull::Config::default()
            })
            .await
            .map_err(JetStreamError::undeclared)
    }

    /// Declares the stream and the listener's consumer again, as when the NATS server lost what it held.
    async fn declared_again(
        &self,
        listener: &Arc<dyn Listener>,
    ) -> Result<PullConsumer, JetStreamError> {
        self.jetstream.declare().await?;
        let stream = self
            .jetstream
            .context()
            .get_stream(self.jetstream.stream_name())
            .await
            .map_err(JetStreamError::undeclared)?;

        self.declared_for(&stream, listener).await
    }

    async fn no_longer_declared_removed(
        &self,
        stream: &async_nats::jetstream::stream::Stream,
    ) -> Result<(), JetStreamError> {
        let named: Vec<String> = self
            .listeners
            .iter()
            .map(|listener| listener.named().to_string())
            .collect();
        let mut consumers = stream.consumers();
        let mut undeclared = Vec::new();
        while let Some(consumer) = consumers.next().await {
            let consumer = consumer.map_err(JetStreamError::undeclared)?;
            let Some(durable) = consumer.config.durable_name else {
                continue;
            };
            if named.contains(&durable) {
                continue;
            }
            if consumer.num_waiting > 0 {
                tracing::info!(consumer = %durable, "no listener here is named after this consumer any more, but an instance still pulls from it, so it is left until a later start");
            } else {
                undeclared.push(durable);
            }
        }
        for durable in undeclared {
            stream
                .delete_consumer(&durable)
                .await
                .map_err(JetStreamError::undeclared)?;
            tracing::info!(consumer = %durable, "no listener is named after this consumer any more, so it is removed with what it held");
        }

        Ok(())
    }

    /// Pulls until stopped. Stopped, it pulls nothing more, and settles what it holds before it returns.
    pub async fn run(self, stopped: watch::Receiver<bool>) {
        let consumer = Arc::new(self);
        let mut running = JoinSet::new();
        for listener in &consumer.listeners {
            for _ in 0..consumer.for_each_listener {
                running.spawn(consumer.clone().pulling(listener.clone(), stopped.clone()));
            }
        }

        while running.join_next().await.is_some() {}
    }

    async fn pulling(
        self: Arc<Self>,
        listener: Arc<dyn Listener>,
        mut stopped: watch::Receiver<bool>,
    ) {
        let mut pulled_from = None;
        loop {
            if *stopped.borrow() {
                return;
            }
            let from = match pulled_from.take() {
                Some(from) => from,
                None => match self.listeners_consumer(&listener).await {
                    Some(from) => from,
                    None => {
                        tokio::select! {
                            _ = stopped.changed() => return,
                            _ = tokio::time::sleep(self.look_every) => continue,
                        }
                    }
                },
            };
            let waited = tokio::select! {
                _ = stopped.changed() => return,
                waited = self.next_waiting(&from) => waited,
            };
            match waited {
                Waited::One(first) => self.take_in_turn(&listener, &from, *first).await,
                Waited::Nothing => {}
                Waited::Unpullable => continue,
            }
            pulled_from = Some(from);
        }
    }

    async fn listeners_consumer(&self, listener: &Arc<dyn Listener>) -> Option<PullConsumer> {
        let found = async {
            self.jetstream
                .context()
                .get_stream(self.jetstream.stream_name())
                .await?
                .get_consumer::<pull::Config>(&listener.named().to_string())
                .await
        };

        let missing = match found.await {
            Ok(consumer) => return Some(consumer),
            Err(why) => why,
        };
        tracing::warn!(listener = %listener.named(), error = %missing, "the listener's consumer could not be found, so it is declared again");

        match self.declared_again(listener).await {
            Ok(consumer) => {
                tracing::info!(listener = %listener.named(), "the listener's consumer was declared again");

                Some(consumer)
            }
            Err(why) => {
                tracing::error!(listener = %listener.named(), error = %why, "the listener's consumer could not be declared again");

                None
            }
        }
    }

    /// The next message waiting for the listener, once there is one, or nothing after a while.
    /// It holds no room while it waits.
    /// A consumer that cannot be pulled from, as when the NATS server lost it, is told apart,
    /// so the listener looks for its consumer anew.
    async fn next_waiting(&self, from: &PullConsumer) -> Waited {
        let mut batch = match from
            .batch()
            .max_messages(1)
            .expires(self.look_every)
            .messages()
            .await
        {
            Ok(batch) => batch,
            Err(why) => {
                tracing::warn!(error = %why, "a listener's messages could not be pulled");
                tokio::time::sleep(self.look_every).await;

                return Waited::Unpullable;
            }
        };

        match batch.next().await {
            Some(Ok(first)) => Waited::One(Box::new(first)),
            Some(Err(_)) | None => Waited::Nothing,
        }
    }

    /// Takes the room of the listener's feature and a place among those handled at once,
    /// then hands the listener the message together with what else waits, up to `at_most` in all.
    async fn take_in_turn(
        &self,
        listener: &Arc<dyn Listener>,
        from: &PullConsumer,
        first: async_nats::jetstream::Message,
    ) {
        let pulled_at = Instant::now();
        let limit = listener.concurrency_limit();
        let (_room, _handling) = self
            .still_in_hand(&[&first], pulled_at, async {
                let room = match &limit {
                    Some(limit) => Some(limit.room().await),
                    None => None,
                };
                let handling = self
                    .handling
                    .acquire()
                    .await
                    .expect("the consumer never closes its limit");

                (room, handling)
            })
            .await;
        let mut pulled = vec![first];
        pulled.extend(self.waiting_already(from, self.at_most - 1).await);
        self.take_all(listener, pulled, pulled_at).await;
    }

    /// The messages already waiting for the listener, up to `at_most`, pulled in one go.
    async fn waiting_already(
        &self,
        from: &PullConsumer,
        at_most: usize,
    ) -> Vec<async_nats::jetstream::Message> {
        if at_most == 0 {
            return Vec::new();
        }
        let Ok(mut batch) = from.fetch().max_messages(at_most).messages().await else {
            return Vec::new();
        };
        let mut waiting = Vec::new();
        while let Some(Ok(message)) = batch.next().await {
            waiting.push(message);
        }

        waiting
    }

    /// Hands the messages the listener is to handle to it together,
    /// and settles each by what the listener answered for it.
    async fn take_all(
        &self,
        listener: &Arc<dyn Listener>,
        pulled: Vec<async_nats::jetstream::Message>,
        pulled_at: Instant,
    ) {
        let mut taken = Vec::with_capacity(pulled.len());
        for each in pulled {
            if let Some(handed) = self.to_be_handed(listener, &each).await {
                taken.push((each, handed));
            }
        }
        if taken.is_empty() {
            return;
        }
        let handed: Vec<Message> = taken.iter().map(|(_, handed)| handed.clone()).collect();
        let in_hand: Vec<&async_nats::jetstream::Message> =
            taken.iter().map(|(pulled, _)| pulled).collect();
        let answered = self
            .still_in_hand(&in_hand, pulled_at, listener.handle_all(&handed))
            .await;
        for ((pulled, handed), answer) in taken.into_iter().zip(answered) {
            self.settled_by(listener, &pulled, &handed, answer).await;
        }
    }

    /// What the listener is to be handed of a pulled message: the message itself, or what a redelivery to it carries.
    /// A message that is no message, a redelivery to another listener and one that cannot be read are settled at once.
    async fn to_be_handed(
        &self,
        listener: &Arc<dyn Listener>,
        pulled: &async_nats::jetstream::Message,
    ) -> Option<Message> {
        let message: Message = match serde_json::from_slice(&pulled.payload) {
            Ok(message) => message,
            Err(why) => {
                tracing::error!(listener = %listener.named(), subject = %pulled.subject, error = %why, "a pulled message is no message, so it is dropped");
                self.settled(pulled.ack_with(AckKind::Term).await);

                return None;
            }
        };
        match message.redelivered() {
            None => Some(message),
            Some(Ok((named, carried))) if named == listener.named() => Some(carried),
            Some(Ok(_)) => {
                self.settled(pulled.double_ack().await);

                None
            }
            Some(Err(why)) => {
                tracing::error!(listener = %listener.named(), message = %message.id, error = %why, "a redelivery cannot be read, so it is dropped");
                self.settled(pulled.ack_with(AckKind::Term).await);

                None
            }
        }
    }

    /// Settles a pulled message by what the listener answered:
    /// taken once handled, offered again once refused, and given up on once the attempts ran out.
    async fn settled_by(
        &self,
        listener: &Arc<dyn Listener>,
        pulled: &async_nats::jetstream::Message,
        handed: &Message,
        answer: Result<(), messaging::NotHandled>,
    ) {
        let refused = match answer {
            Ok(()) => {
                self.settled(pulled.double_ack().await);

                return;
            }
            Err(refused) => refused,
        };
        let attempts = pulled
            .info()
            .map(|info| i32::try_from(info.delivered).unwrap_or(i32::MAX))
            .unwrap_or(1);
        let why = messaging::down_to_the_cause(&refused);
        if attempts >= self.attempts && !handed.tells_of_giving_up() {
            tracing::error!(listener = %listener.named(), routing = %handed.routing, message = %handed.id, attempts, error = %why, "a listener refused a message until the attempts ran out");
            messaging::count_giving_up(&listener.named());
            let given_up =
                Message::giving_up(&listener.named(), handed, attempts, &why, self.clock.now());
            match self.jetstream.publisher().publish(given_up).await {
                Ok(()) => self.settled(pulled.double_ack().await),
                Err(unannounced) => {
                    tracing::error!(listener = %listener.named(), error = %unannounced, "giving up could not be announced, so the message is offered again");
                    self.offered_again(pulled, attempts).await;
                }
            }
        } else {
            tracing::warn!(listener = %listener.named(), routing = %handed.routing, attempts, error = %why, "a listener refused a message, so it will be offered again");
            self.offered_again(pulled, attempts).await;
        }
    }

    async fn offered_again(&self, pulled: &async_nats::jetstream::Message, attempts: i32) {
        let again_after = messaging::again_after(attempts).unsigned_abs();
        self.settled(pulled.ack_with(AckKind::Nak(Some(again_after))).await);
    }

    /// Waits for `work`, telling JetStream every third of its wait that the messages are still in hand,
    /// so a long handling does not have them offered to another.
    /// It stops telling so once they were in hand for `in_hand_at_most`, and only waits then.
    async fn still_in_hand<T>(
        &self,
        pulled: &[&async_nats::jetstream::Message],
        pulled_at: Instant,
        work: impl Future<Output = T>,
    ) -> T {
        let every = self.ack_wait / 3;
        let mut telling = tokio::time::interval_at(Instant::now() + every, every);
        let letting_go = tokio::time::sleep_until(pulled_at + self.in_hand_at_most);
        tokio::pin!(work);
        tokio::pin!(letting_go);
        loop {
            tokio::select! {
                done = &mut work => return done,
                () = &mut letting_go => {
                    for each in pulled {
                        tracing::error!(subject = %each.subject, "a message was in hand too long, so it is let go and offered again");
                    }

                    return work.await;
                }
                _ = telling.tick() => {
                    for each in pulled {
                        if let Err(why) = each.ack_with(AckKind::Progress).await {
                            tracing::warn!(error = %why, "a message's handling could not be told to go on");
                        }
                    }
                }
            }
        }
    }

    fn settled<E: std::fmt::Display>(&self, written: Result<(), E>) {
        if let Err(why) = written {
            tracing::error!(error = %why, "a message could not be settled, so it will be offered again once its wait runs out");
        }
    }
}
