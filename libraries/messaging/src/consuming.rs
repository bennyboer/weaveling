use std::collections::HashMap;
use std::error::Error;
use std::sync::{Arc, Mutex};

use clock::Clock;

use runtime::Tasks;
use tokio::sync::{Notify, Semaphore, watch};

use crate::delivering;
use crate::delivering::{ATTEMPTS, Deliveries, Queued};
use crate::in_process::InProcessDispatcher;
use crate::listening::{Delivery, Listener, ListenerName, NotHandled, Woken};
use crate::message::Message;
use time::OffsetDateTime;

/// How often each consumer looks without being woken: for a claim that ran out, or a wake-up missed.
/// New deliveries wake their listener's consumers, and a refused one is looked for again when it is due.
pub const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// How many deliveries a consumer claims at once.
/// It keeps its feature's room while it handles them, so a small batch lets the feature's
/// other listeners take their turn soon, and each is handled long before its claim runs out.
pub const AT_MOST: i64 = 16;

pub const CONSUMERS_FOR_EACH_LISTENER: usize = 1;

pub const HANDLED_AT_ONCE: usize = 16;

/// What a listener said when it refused a message, with every cause beneath it, as one line.
pub fn down_to_the_cause(refused: &NotHandled) -> String {
    let mut saying = refused.to_string();
    let mut cause = Error::source(refused);

    while let Some(next) = cause {
        saying.push_str(": ");
        saying.push_str(&next.to_string());
        cause = next.source();
    }

    saying
}

/// What one look for a listener's deliveries took, and when the earliest it refused is due again.
#[derive(Default)]
struct Drained {
    taken: usize,
    next_retry: Option<OffsetDateTime>,
}

pub struct DeliveryConsumer {
    dispatcher: Arc<InProcessDispatcher>,
    deliveries: Arc<dyn Deliveries>,
    clock: Arc<dyn Clock>,
    attempts: i32,
    look_every: std::time::Duration,
    at_most: i64,
    for_each_listener: usize,
    handling: Arc<Semaphore>,
}

impl DeliveryConsumer {
    pub fn new(
        dispatcher: Arc<InProcessDispatcher>,
        deliveries: Arc<dyn Deliveries>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            dispatcher,
            deliveries,
            clock,
            attempts: ATTEMPTS,
            look_every: LOOK_EVERY,
            at_most: AT_MOST,
            for_each_listener: CONSUMERS_FOR_EACH_LISTENER,
            handling: Arc::new(Semaphore::new(HANDLED_AT_ONCE)),
        }
    }

    /// How many consumers take each listener's deliveries at once, at least one.
    /// With more than one, a listener may handle its messages out of the order they came in.
    pub fn with_consumers_for_each_listener(mut self, consumers: usize) -> Self {
        self.for_each_listener = consumers.max(1);
        self
    }

    /// How many messages all consumers together handle at once, at least one.
    /// A listener held up keeps one of them, so as many held up at once hold up every other.
    pub fn handling_at_most_at_once(mut self, messages: usize) -> Self {
        self.handling = Arc::new(Semaphore::new(messages.max(1)));
        self
    }

    pub fn giving_up_after(mut self, attempts: i32) -> Self {
        self.attempts = attempts;
        self
    }

    pub fn looking_every(mut self, look_every: std::time::Duration) -> Self {
        self.look_every = look_every;
        self
    }

    /// Consumes until stopped: each listener has consumers of its own, so one listener held up holds up no other.
    /// A listener registered once this runs gets its consumers as it is registered.
    pub async fn run(self, mut stopped: watch::Receiver<bool>) {
        let consumer = Arc::new(self);
        let wakes = Arc::new(Mutex::new(HashMap::new()));
        let mut registered = consumer.dispatcher.when_registered();
        let mut running = Tasks::new();
        running.spawn(consumer.clone().waking(wakes.clone(), stopped.clone()));
        let mut consumed = 0;
        loop {
            let listeners = consumer.dispatcher.listeners();
            for listener in &listeners[consumed..] {
                for _ in 0..consumer.for_each_listener {
                    let wake = Arc::new(Notify::new());
                    wakes
                        .lock()
                        .expect("wakes lock poisoned")
                        .entry(listener.named())
                        .or_insert_with(Vec::new)
                        .push(wake.clone());
                    running.spawn(consumer.clone().consuming(
                        listener.clone(),
                        wake,
                        stopped.clone(),
                    ));
                }
            }
            consumed = listeners.len();

            tokio::select! {
                _ = stopped.changed() => break,
                joined = registered.changed() => {
                    if joined.is_err() {
                        let _ = stopped.changed().await;
                        break;
                    }
                }
            }
        }

        while running.join_next().await.is_some() {}
    }

    async fn consuming(
        self: Arc<Self>,
        listener: Arc<dyn Listener>,
        wake: Arc<Notify>,
        mut stopped: watch::Receiver<bool>,
    ) {
        let mut next_retry: Option<OffsetDateTime> = None;
        loop {
            if *stopped.borrow() {
                return;
            }
            let drained = self.drain_for(&listener, self.at_most).await;
            if drained.taken as i64 >= self.at_most {
                continue;
            }
            let now = self.clock.now();
            next_retry = [next_retry.filter(|at| *at > now), drained.next_retry]
                .into_iter()
                .flatten()
                .min();
            let look = next_retry.map_or(self.look_every, |at| {
                self.look_every
                    .min(std::time::Duration::try_from(at - now).unwrap_or_default())
            });

            tokio::select! {
                _ = stopped.changed() => return,
                () = runtime::sleep(look) => {}
                () = wake.notified() => {}
            }
        }
    }

    /// Wakes the consumers of the listener a delivery waits for, or every consumer when that is not known.
    async fn waking(
        self: Arc<Self>,
        wakes: Arc<Mutex<HashMap<ListenerName, Vec<Arc<Notify>>>>>,
        mut stopped: watch::Receiver<bool>,
    ) {
        let mut told = match self.deliveries.wakes().await {
            Ok(told) => told,
            Err(why) => {
                tracing::warn!(error = %why, "the deliveries cannot be listened to, so the consumers poll alone");

                return;
            }
        };

        loop {
            tokio::select! {
                _ = stopped.changed() => return,
                woken = told.woken() => {
                    let wakes = wakes.lock().expect("wakes lock poisoned");
                    match woken {
                        Woken::For(listener) => wakes
                            .get(&listener)
                            .into_iter()
                            .flatten()
                            .for_each(|wake| wake.notify_one()),
                        Woken::Everyone => wakes
                            .values()
                            .flatten()
                            .for_each(|wake| wake.notify_one()),
                    }
                }
            }
        }
    }

    /// Takes what is due for each listener in turn, at most `at_most` for each.
    /// A delivery for a listener nobody registered is not taken, so it waits for one that is.
    pub async fn drain(&self, at_most: i64) -> usize {
        let mut taken = 0;
        for listener in self.dispatcher.listeners() {
            taken += self.drain_for(&listener, at_most).await.taken;
        }

        taken
    }

    async fn drain_for(&self, listener: &Arc<dyn Listener>, at_most: i64) -> Drained {
        let limit = listener.concurrency_limit();
        let _room = match &limit {
            Some(limit) => Some(limit.room().await),
            None => None,
        };
        let _handling = self
            .handling
            .acquire()
            .await
            .expect("the consumer never closes its limit");
        let now = self.clock.now();

        let claimed = match self
            .deliveries
            .claim_due(&listener.named(), now, at_most)
            .await
        {
            Ok(claimed) => claimed,
            Err(why) => {
                tracing::error!(
                    listener = %listener.named(),
                    error = %why,
                    "the deliveries could not be claimed"

                );

                return Drained {
                    taken: 0,
                    next_retry: Some(now + delivering::BACKOFF),
                };
            }
        };
        let taken = claimed.len();
        let mut next_retry: Option<OffsetDateTime> = None;

        let messages: Vec<Message> = claimed
            .iter()
            .map(|queued| queued.message.clone())
            .collect();
        let answered = listener.handle_all(&messages).await;
        for (queued, answer) in claimed.into_iter().zip(answered) {
            let refused = match answer {
                Ok(()) => {
                    self.settled(self.deliveries.mark_as_handled(&queued).await);

                    continue;
                }
                Err(refused) => refused,
            };

            if listener.delivery() == Delivery::Fleeting {
                tracing::debug!(
                    listener = %queued.listener,
                    error = %refused,
                    "a fleeting listener let a message go by"
                );
                self.settled(self.deliveries.mark_as_handled(&queued).await);

                continue;
            }

            let spent =
                queued.attempts + 1 >= self.attempts && !queued.message.tells_of_giving_up();
            let why = crate::down_to_the_cause(&refused);

            if spent {
                tracing::error!(
                    listener = %queued.listener,
                    routing = %queued.message.routing,
                    message = %queued.message.id,
                    attempts = queued.attempts + 1,
                    error = %why,
                    "a listener refused a message until the attempts ran out"
                );
                crate::count_giving_up(&queued.listener);
                let now = self.clock.now();
                self.settled(
                    self.deliveries
                        .give_up(
                            &queued,
                            &self.giving_up_told_to_who_hears(&queued, &why, now),
                        )
                        .await,
                );
            } else {
                tracing::warn!(
                    listener = %queued.listener,
                    routing = %queued.message.routing,
                    attempts = queued.attempts + 1,
                    error = %why,
                    "a listener refused a message, so it will be offered again"

                );
                let again_at = self.clock.now() + delivering::again_after(queued.attempts + 1);
                next_retry = Some(next_retry.map_or(again_at, |earlier| earlier.min(again_at)));
                self.settled(
                    self.deliveries
                        .mark_as_refused(&queued, &why, again_at)
                        .await,
                );
            }
        }

        Drained { taken, next_retry }
    }

    /// Each listener that hears that a delivery was given up on, with the message telling it.
    fn giving_up_told_to_who_hears(
        &self,
        queued: &Queued,
        why: &str,
        now: OffsetDateTime,
    ) -> Vec<(ListenerName, Message)> {
        self.dispatcher.handed_to_who_hears(&Message::giving_up(
            &queued.listener,
            &queued.message,
            queued.attempts + 1,
            why,
            now,
        ))
    }

    fn settled<E: std::fmt::Display>(&self, written: Result<(), E>) {
        if let Err(why) = written {
            tracing::error!(error = %why, "a delivery could not be settled, so it will be offered again when its claim expires");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use clock::FixedClock;
    use serde_json::json;
    use thiserror::Error;
    use time::Duration;

    use super::*;
    use crate::concurrency_limit::ConcurrencyLimit;
    use crate::deliveries::InMemoryDeliveries;
    use crate::delivering::CLAIM_FOR;
    use crate::listening::{Listener, ListenerName, NotHandled, Publisher};
    use crate::message::Message;
    use crate::routing::{RoutingKey, Subscription};

    #[derive(Debug, Error)]
    #[error("the projection had not landed")]
    struct Lagging;

    struct Fussy {
        name: &'static str,
        delivery: Delivery,
        refusals: AtomicUsize,
        heard: Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl Listener for Fussy {
        fn named(&self) -> ListenerName {
            ListenerName::parse(self.name).expect("a plain name is fine")
        }

        fn listens_to(&self) -> Vec<Subscription> {
            vec![Subscription::parse("#").expect("a plain pattern is fine")]
        }

        fn delivery(&self) -> Delivery {
            self.delivery
        }

        async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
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
                .push(message.routing.to_string());

            Ok(())
        }
    }

    impl Fussy {
        fn refusing(name: &'static str, times: usize) -> Arc<Self> {
            Arc::new(Self {
                name,
                delivery: Delivery::Kept,
                refusals: AtomicUsize::new(times),
                heard: Mutex::new(Vec::new()),
            })
        }

        fn fleeting(name: &'static str) -> Arc<Self> {
            Arc::new(Self {
                name,
                delivery: Delivery::Fleeting,
                refusals: AtomicUsize::new(usize::MAX),
                heard: Mutex::new(Vec::new()),
            })
        }

        fn how_many(&self) -> usize {
            self.heard.lock().expect("lock poisoned").len()
        }
    }

    struct Keeping {
        told: Mutex<Vec<crate::GaveUp>>,
    }

    #[async_trait::async_trait]
    impl Listener for Keeping {
        fn named(&self) -> ListenerName {
            ListenerName::parse("keep-refusals").expect("a plain name is fine")
        }

        fn listens_to(&self) -> Vec<Subscription> {
            vec![Subscription::parse(crate::GIVEN_UP).expect("a plain pattern is fine")]
        }

        async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
            let told = message.given_up().expect("only announcements are heard");
            self.told.lock().expect("lock poisoned").push(told);

            Ok(())
        }
    }

    impl Keeping {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                told: Mutex::new(Vec::new()),
            })
        }

        fn told(&self) -> Vec<crate::GaveUp> {
            self.told.lock().expect("lock poisoned").clone()
        }
    }

    struct HeldUp;

    #[async_trait::async_trait]
    impl Listener for HeldUp {
        fn named(&self) -> ListenerName {
            ListenerName::parse("index-outline-appearances").expect("a plain name is fine")
        }

        fn listens_to(&self) -> Vec<Subscription> {
            vec![Subscription::parse("#").expect("a plain pattern is fine")]
        }

        async fn handle(&self, _message: &Message) -> Result<(), NotHandled> {
            tokio::time::sleep(std::time::Duration::from_secs(60 * 60)).await;

            Ok(())
        }
    }

    #[derive(Default)]
    struct Crowded {
        now: AtomicUsize,
        most: AtomicUsize,
        heard: AtomicUsize,
    }

    struct Crowding {
        name: &'static str,
        crowd: Arc<Crowded>,
    }

    #[async_trait::async_trait]
    impl Listener for Crowding {
        fn named(&self) -> ListenerName {
            ListenerName::parse(self.name).expect("a plain name is fine")
        }

        fn listens_to(&self) -> Vec<Subscription> {
            vec![Subscription::parse("#").expect("a plain pattern is fine")]
        }

        async fn handle(&self, _message: &Message) -> Result<(), NotHandled> {
            let now = self.crowd.now.fetch_add(1, Ordering::SeqCst) + 1;
            self.crowd.most.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            self.crowd.now.fetch_sub(1, Ordering::SeqCst);
            self.crowd.heard.fetch_add(1, Ordering::SeqCst);

            Ok(())
        }
    }

    struct Together {
        heard_together: Mutex<Vec<usize>>,
    }

    #[async_trait::async_trait]
    impl Listener for Together {
        fn named(&self) -> ListenerName {
            ListenerName::parse("keep-together").expect("a plain name is fine")
        }

        fn listens_to(&self) -> Vec<Subscription> {
            vec![Subscription::parse("#").expect("a plain pattern is fine")]
        }

        async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
            match message.routing.to_string().as_str() {
                "idea.refused" => Err(NotHandled::because(
                    self.named(),
                    message.routing.clone(),
                    Lagging,
                )),
                _ => Ok(()),
            }
        }

        async fn handle_all(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
            self.heard_together
                .lock()
                .expect("lock poisoned")
                .push(messages.len());
            let mut answered = Vec::new();
            for message in messages {
                answered.push(self.handle(message).await);
            }

            answered
        }
    }

    #[tokio::test]
    async fn what_waits_for_a_listener_is_handed_over_together_and_each_settled_by_its_answer() {
        // given: a listener, and three messages waiting for it, the middle one of which it refuses
        let wired = a_workbench();
        let together = Arc::new(Together {
            heard_together: Mutex::new(Vec::new()),
        });
        wired.dispatcher.listen(together.clone());
        for routing in ["idea.captured", "idea.refused", "idea.renamed"] {
            wired.publish(routing).await;
        }

        // when: the consumer drains what waits
        wired.consumer().drain(AT_MOST).await;

        // then: the three were handed over together
        assert_eq!(
            *together.heard_together.lock().expect("lock poisoned"),
            vec![3]
        );
        // and: only the refused one still waits
        assert_eq!(wired.waiting().await, 1);
    }

    fn a_message(routing: &str) -> Message {
        Message::opening(
            RoutingKey::parse(routing).expect("a plain key is fine"),
            json!({ "nothing": "much" }),
            clock::at(1_000),
        )
    }

    struct Wired {
        dispatcher: Arc<InProcessDispatcher>,
        deliveries: Arc<InMemoryDeliveries>,
        clock: Arc<FixedClock>,
    }

    fn a_workbench() -> Wired {
        let deliveries = Arc::new(InMemoryDeliveries::new());
        let clock = Arc::new(FixedClock::new(clock::at(1_000)));

        Wired {
            dispatcher: Arc::new(InProcessDispatcher::queueing_to(deliveries.clone())),
            deliveries,
            clock,
        }
    }

    impl Wired {
        fn consumer(&self) -> DeliveryConsumer {
            DeliveryConsumer::new(
                self.dispatcher.clone(),
                self.deliveries.clone(),
                self.clock.clone(),
            )
        }

        async fn publish(&self, routing: &str) {
            self.dispatcher
                .publish(a_message(routing))
                .await
                .expect("handing a message over should succeed");
        }

        async fn waiting(&self) -> usize {
            self.deliveries.waiting().await.expect("counting")
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_backlog_larger_than_one_batch_is_handled_without_waiting_for_the_next_look() {
        // given: a listener
        let wired = a_workbench();
        let coping = Fussy::refusing("catalogue-idea", 0);
        wired.dispatcher.listen(coping.clone());
        // and: more messages for it than one batch takes
        let backlog = 3 * AT_MOST as usize;
        for _ in 0..backlog {
            wired.publish("idea.captured").await;
        }

        // when: a consumer starts that looks only once an hour
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(
            wired
                .consumer()
                .looking_every(std::time::Duration::from_secs(60 * 60))
                .run(stopped),
        );

        // then: the listener hears all of them
        let mut heard = 0;
        for _ in 0..200 {
            heard = coping.how_many();
            if heard == backlog {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            heard, backlog,
            "the messages woke the consumer once, so what one batch left would wait for the next look"
        );
        stopping.send(true).expect("the consumer still runs");
        running.await.expect("the consumer stops");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_listener_held_up_holds_up_no_other() {
        // given: a listener held up by whatever it is given, and one that copes
        let wired = a_workbench();
        wired.dispatcher.listen(Arc::new(HeldUp));
        let coping = Fussy::refusing("catalogue-idea", 0);
        wired.dispatcher.listen(coping.clone());
        // and: a consumer running
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(wired.consumer().run(stopped));

        // when: a message for both is published, and then another
        wired.publish("idea.captured").await;
        wired.publish("idea.renamed").await;

        // then: the one that copes hears both while the other is still held up by the first
        let mut heard = 0;
        for _ in 0..200 {
            heard = coping.how_many();
            if heard == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            heard, 2,
            "each listener has consumers of its own, as each has a queue of its own over a broker"
        );
        stopping.send(true).expect("the consumer still runs");
        running.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_listener_registered_once_the_consumer_runs_is_consumed_for_too() {
        // given: a consumer running before any listener is registered, as the server starts its relays
        let wired = a_workbench();
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(wired.consumer().run(stopped));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        // when: a listener is registered and a message for it published
        let coping = Fussy::refusing("catalogue-idea", 0);
        wired.dispatcher.listen(coping.clone());
        wired.publish("idea.captured").await;

        // then: it hears it
        let mut heard = 0;
        for _ in 0..200 {
            heard = coping.how_many();
            if heard == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            heard, 1,
            "the features register their listeners as the routes are built, after the relays started"
        );
        stopping.send(true).expect("the consumer still runs");
        running.await.expect("the consumer stops");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_refused_delivery_is_offered_again_when_due_rather_than_at_the_next_look() {
        // given: a listener that refuses once
        let wired = a_workbench();
        let fussy = Fussy::refusing("catalogue-idea", 1);
        wired.dispatcher.listen(fussy.clone());
        // and: a consumer on the real clock, looking only once an hour
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(
            DeliveryConsumer::new(
                wired.dispatcher.clone(),
                wired.deliveries.clone(),
                Arc::new(clock::SystemClock),
            )
            .looking_every(std::time::Duration::from_secs(60 * 60))
            .run(stopped),
        );

        // when: a message for it is published
        wired.publish("idea.captured").await;

        // then: it hears it once its retry is due, long before the next look
        let mut heard = 0;
        for _ in 0..200 {
            heard = fussy.how_many();
            if heard == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            heard, 1,
            "nothing wakes a consumer for its own retry, so it has to look when the retry is due"
        );
        stopping.send(true).expect("the consumer still runs");
        running.await.expect("the consumer stops");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_more_messages_are_handled_at_once_than_allowed() {
        // given: a listener held up by whatever it is given, and one that copes
        let wired = a_workbench();
        wired.dispatcher.listen(Arc::new(HeldUp));
        let coping = Fussy::refusing("catalogue-idea", 0);
        wired.dispatcher.listen(coping.clone());
        // and: a consumer handling one message at a time
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(wired.consumer().handling_at_most_at_once(1).run(stopped));
        // and: a message both hear, which the held-up one keeps the one place with
        wired.publish("outline.step").await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // when: a second message is published
        wired.publish("idea.captured").await;
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;

        // then: the coping one does not hear the second
        assert!(
            coping.how_many() < 2,
            "both hear the first message, and once the held-up listener took the one place, nothing else is handled"
        );
        stopping.send(true).expect("the consumer still runs");
        running.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_features_listeners_handle_no_more_at_once_than_its_limit() {
        // given: three listeners of one feature sharing a limit of two
        let wired = a_workbench();
        let crowd = Arc::new(Crowded::default());
        let limit = ConcurrencyLimit::of(2);
        for name in ["catalogue-idea", "pin-idea", "index-pins"] {
            wired.dispatcher.listen(limit.applied_to(Arc::new(Crowding {
                name,
                crowd: crowd.clone(),
            })));
        }
        // and: four messages each of them hears
        for _ in 0..4 {
            wired.publish("idea.captured").await;
        }

        // when: a consumer runs
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(wired.consumer().run(stopped));

        // then: all twelve are handled
        for _ in 0..400 {
            if crowd.heard.load(Ordering::SeqCst) == 12 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(crowd.heard.load(Ordering::SeqCst), 12);
        // and: never more than two at once
        assert_eq!(
            crowd.most.load(Ordering::SeqCst),
            2,
            "a third at once would take a connection the feature keeps for its requests"
        );
        stopping.send(true).expect("the consumer still runs");
        running.await.expect("the consumer stops");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_listener_waiting_for_its_features_room_holds_up_no_other_feature() {
        // given: a listener of a feature whose one room is taken
        let wired = a_workbench();
        let limit = ConcurrencyLimit::of(1);
        let _taken = limit.room().await;
        let waiting = Fussy::refusing("pin-idea", 0);
        wired.dispatcher.listen(limit.applied_to(waiting.clone()));
        // and: a listener of another feature
        let other = Fussy::refusing("catalogue-idea", 0);
        wired.dispatcher.listen(other.clone());
        // and: a consumer handling one message at a time in all
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(wired.consumer().handling_at_most_at_once(1).run(stopped));

        // when: two messages both hear are published
        wired.publish("outline.step").await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        wired.publish("idea.captured").await;

        // then: the other feature's listener hears both
        let mut heard = 0;
        for _ in 0..200 {
            heard = other.how_many();
            if heard == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            heard, 2,
            "one waiting for its feature's room must not sit on a place every feature shares"
        );
        // and: the one waiting for its feature's room heard nothing yet
        assert_eq!(waiting.how_many(), 0);
        stopping.send(true).expect("the consumer still runs");
        running.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_delivery_waiting_for_its_features_room_is_not_claimed_yet() {
        // given: a listener of a feature whose one room is taken
        let wired = a_workbench();
        let limit = ConcurrencyLimit::of(1);
        let _taken = limit.room().await;
        wired
            .dispatcher
            .listen(limit.applied_to(Fussy::refusing("pin-idea", 0)));
        // and: a consumer running
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(wired.consumer().run(stopped));

        // when: a message for it is published
        wired.publish("outline.step").await;
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;

        // then: the waiting listener's delivery is still there to claim
        let unclaimed = wired
            .deliveries
            .claim_due(
                &ListenerName::parse("pin-idea").expect("a plain name is fine"),
                wired.clock.now(),
                AT_MOST,
            )
            .await
            .expect("claiming should succeed");
        assert_eq!(
            unclaimed.len(),
            1,
            "a claim taken before waiting could run out, and another consumer would handle it twice"
        );
        stopping.send(true).expect("the consumer still runs");
        running.abort();
    }

    #[tokio::test]
    async fn a_listener_that_refuses_once_is_offered_the_message_again() {
        // given: a listener that refuses once
        let wired = a_workbench();
        let fussy = Fussy::refusing("catalogue-idea", 1);
        wired.dispatcher.listen(fussy.clone());
        // and: a message for it
        wired.publish("idea.captured").await;

        // when: deliveries are taken
        wired.consumer().drain(16).await;
        // then: it was refused
        assert_eq!(fussy.how_many(), 0, "the first offer was refused");
        // and: the message still waits
        assert_eq!(wired.waiting().await, 1);

        // when: deliveries are taken once the retry is due
        wired
            .clock
            .set(clock::at(1_000) + delivering::again_after(1) + Duration::seconds(1));
        wired.consumer().drain(16).await;

        // then: the listener heard it
        assert_eq!(
            fussy.how_many(),
            1,
            "a refusal is a retry, which is the whole of what Delivery::Kept promises"
        );
        // and: nothing waits any more
        assert_eq!(wired.waiting().await, 0);
    }

    #[tokio::test]
    async fn a_retry_reaches_only_the_listener_that_refused() {
        // given: a listener that copes and one that refuses once
        let wired = a_workbench();
        let coping = Fussy::refusing("catalogue-idea", 0);
        let fussy = Fussy::refusing("unpin-discarded-idea", 1);
        wired.dispatcher.listen(coping.clone());
        wired.dispatcher.listen(fussy.clone());
        // and: a message for both
        wired.publish("idea.discarded").await;

        // when: deliveries are taken, and again once the retry is due
        wired.consumer().drain(16).await;
        wired
            .clock
            .set(clock::at(1_000) + delivering::again_after(1) + Duration::seconds(1));
        wired.consumer().drain(16).await;

        // then: the refusing one heard it once
        assert_eq!(fussy.how_many(), 1);
        // and: so did the coping one
        assert_eq!(
            coping.how_many(),
            1,
            "each listener has its own queue and acks on its own, so one failing must never \
             hand the message to another a second time"
        );
    }

    #[tokio::test]
    async fn a_listener_that_never_copes_gives_the_message_up() {
        // given: a listener that always refuses
        let wired = a_workbench();
        wired
            .dispatcher
            .listen(Fussy::refusing("catalogue-idea", 100));
        // and: a message for it
        wired.publish("idea.captured").await;

        // when: every attempt is made
        let mut now = clock::at(1_000);
        for attempt in 1..=ATTEMPTS {
            wired.clock.set(now);
            wired.consumer().drain(16).await;
            now = now + delivering::again_after(attempt) + Duration::seconds(1);
        }

        // then: what waits is no longer the message, only the announcement that it gave up,
        // as the listener hears everything
        let waiting = wired
            .deliveries
            .claim_due(
                &ListenerName::parse("catalogue-idea").expect("plain"),
                now,
                16,
            )
            .await
            .expect("claiming should succeed");
        assert_eq!(
            waiting
                .iter()
                .map(|queued| queued.message.routing.to_string())
                .collect::<Vec<_>>(),
            vec![crate::GIVEN_UP],
            "a message nobody can handle must not sit in the queue for ever"
        );
    }

    #[tokio::test]
    async fn a_listener_that_gives_up_tells_who_listens_for_it_how_often_it_tried_and_why() {
        // given: a listener that always refuses, and one that keeps what is given up
        let wired = a_workbench();
        wired
            .dispatcher
            .listen(Fussy::refusing("catalogue-idea", 100));
        let keeping = Keeping::new();
        wired.dispatcher.listen(keeping.clone());
        // and: a message for the first
        wired.publish("idea.captured").await;

        // when: every attempt is made, and then what is due once more
        let mut now = clock::at(1_000);
        for attempt in 1..=ATTEMPTS {
            wired.clock.set(now);
            wired.consumer().drain(16).await;
            now = now + delivering::again_after(attempt) + Duration::seconds(1);
        }
        wired.consumer().drain(16).await;

        // then: the keeper heard once who gave up on what, how often it tried, why and when
        let told = keeping.told();
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].listener.as_str(), "catalogue-idea");
        assert_eq!(told[0].refused.routing.to_string(), "idea.captured");
        assert_eq!(told[0].attempts, ATTEMPTS);
        assert!(told[0].why.contains("had not landed"), "{}", told[0].why);
        assert_eq!(told[0].at, wired.clock.now());
    }

    #[tokio::test]
    async fn a_message_given_up_is_counted_for_its_listener() {
        // given: a recorder that counts
        let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
        let counted = recorder.handle();
        let _counting = metrics::set_default_local_recorder(&recorder);
        // and: a listener that always refuses, and a message for it
        let wired = a_workbench();
        wired
            .dispatcher
            .listen(Fussy::refusing("catalogue-idea", 100));
        wired.publish("idea.captured").await;

        // when: every attempt is made
        let mut now = clock::at(1_000);
        for attempt in 1..=ATTEMPTS {
            wired.clock.set(now);
            wired.consumer().drain(16).await;
            now = now + delivering::again_after(attempt) + Duration::seconds(1);
        }

        // then: giving up on it was counted once, for the listener that refused
        let rendered = counted.render();
        assert!(
            rendered.contains("weaveling_messages_given_up_total{listener=\"catalogue-idea\"} 1"),
            "{rendered}"
        );
    }

    #[tokio::test]
    async fn a_message_telling_that_a_listener_gave_up_is_never_given_up_on() {
        // given: a listener that hears everything and refuses twice as often as others may
        let wired = a_workbench();
        let stubborn = Fussy::refusing("keep-refusals", 2 * ATTEMPTS as usize);
        wired.dispatcher.listen(stubborn.clone());
        // and: a message telling that someone gave up
        let telling = Message::giving_up(
            &ListenerName::parse("index-ideas").expect("plain"),
            &a_message("idea.captured"),
            ATTEMPTS,
            "gone",
            clock::at(1_000),
        );
        wired
            .dispatcher
            .publish(telling.clone())
            .await
            .expect("handing a message over should succeed");

        // when: it is tried past the attempts any other message gets
        let mut now = clock::at(1_000);
        for attempt in 1..=2 * ATTEMPTS {
            wired.clock.set(now);
            wired.consumer().drain(16).await;
            now = now + delivering::again_after(attempt) + Duration::seconds(1);
        }

        // then: it still waits, every attempt counted, as giving up on it would lose the only word of a refusal
        let waiting = wired
            .deliveries
            .claim_due(&stubborn.named(), now, 16)
            .await
            .expect("claiming should succeed");
        assert_eq!(
            waiting
                .iter()
                .map(|queued| (queued.message.id, queued.attempts))
                .collect::<Vec<_>>(),
            vec![(telling.id, 2 * ATTEMPTS)]
        );

        // when: the listener copes once that claim ran out
        wired.clock.set(now + CLAIM_FOR + Duration::seconds(1));
        wired.consumer().drain(16).await;

        // then: it is handled at last
        assert_eq!(stubborn.how_many(), 1);
        assert_eq!(wired.waiting().await, 0);
    }

    #[tokio::test]
    async fn a_fleeting_listener_refusing_is_dropped_rather_than_retried() {
        // given: a fleeting listener that refuses
        let wired = a_workbench();
        wired.dispatcher.listen(Fussy::fleeting("board-live"));
        // and: a message for it
        wired.publish("board.pinned").await;

        // when: deliveries are taken
        wired.consumer().drain(16).await;

        // then: nothing waits any more, not even word that it was given up
        assert_eq!(
            wired.waiting().await,
            0,
            "a fleeting message is superseded by the next one, so keeping it would be noise"
        );
    }

    #[tokio::test]
    async fn a_delivery_for_a_listener_nobody_registered_waits_rather_than_dying() {
        // given: a delivery for a listener nobody registered
        let wired = a_workbench();
        wired
            .deliveries
            .enqueue(
                &ListenerName::parse("not-wired-yet").expect("a plain name is fine"),
                &a_message("idea.captured"),
            )
            .await
            .expect("enqueuing should succeed");

        // when: deliveries are taken
        wired.consumer().drain(16).await;

        // then: it still waits
        assert_eq!(
            wired.waiting().await,
            1,
            "a listener missing at startup is a wiring fault to fix, not a message to throw away"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_delivery_is_taken_long_before_the_next_look_would() {
        // given: a listener
        let wired = a_workbench();
        let coping = Fussy::refusing("catalogue-idea", 0);
        wired.dispatcher.listen(coping.clone());

        // and: a consumer looking only every five minutes
        let (stopping, stopped) = watch::channel(false);
        let running = tokio::spawn(
            DeliveryConsumer::new(
                wired.dispatcher.clone(),
                wired.deliveries.clone(),
                wired.clock.clone(),
            )
            .looking_every(std::time::Duration::from_secs(300))
            .run(stopped),
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        // when: a message for it is published
        wired.publish("idea.captured").await;

        // then: the listener hears it long before the next look
        let mut took = false;
        for _ in 0..40 {
            if coping.how_many() == 1 {
                took = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }

        assert!(
            took,
            "looking is five minutes away, so only the notification can have woken the consumer"
        );

        let _ = stopping.send(true);
        let _ = running.await;
    }
}
