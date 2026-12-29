use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use clock::Clock;
use messaging::{Claim, Message, Publisher};
use time::OffsetDateTime;
use tokio::sync::Notify;
use transactions::Transaction;

use messaging::Notifications;

use crate::outbox::{Backlog, CLAIM_FOR, Delivered, Origin, Outbox, OutboxError};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

struct Entry {
    entry: i64,
    origin: Option<(String, String)>,
    message: Message,
    claimed_until: Option<OffsetDateTime>,
    claim: Option<Claim>,
    published_at: Option<OffsetDateTime>,
}

impl Entry {
    /// Whether it is one of the entries named and still held under the claim given.
    fn is_held_under(&self, entries: &[i64], claim: Claim) -> bool {
        entries.contains(&self.entry) && self.claim == Some(claim)
    }
}

#[derive(Default)]
struct Entries {
    held: Vec<Entry>,
    last: i64,
}

pub struct InMemoryOutbox {
    entries: Arc<Mutex<Entries>>,
    publisher: Arc<dyn Publisher>,
    clock: Arc<dyn Clock>,
    waiting: Arc<Notify>,
}

struct Waiting(Arc<Notify>);

impl InMemoryOutbox {
    pub fn new(publisher: Arc<dyn Publisher>, clock: Arc<dyn Clock>) -> Self {
        Self {
            entries: Arc::new(Mutex::new(Entries::default())),
            publisher,
            clock,
            waiting: Arc::new(Notify::new()),
        }
    }

    /// Puts a message in at once, outside any transaction, for a test that needs one waiting.
    #[cfg(test)]
    pub fn enqueue(&self, message: Message) {
        put(&self.entries, &self.waiting, None, message);
    }

    /// Puts a message in once the transaction commits, which is what `Outbox::enqueue_within` does in memory.
    /// The in-memory stores call it directly, as they share the outbox the way a database's stores share its tables.
    pub fn enqueue_after_commit(
        &self,
        transaction: &mut Transaction,
        origin: Origin<'_>,
        message: Message,
    ) {
        let (entries, waiting) = (self.entries.clone(), self.waiting.clone());
        let origin = Some((origin.aggregate.to_owned(), origin.kind.to_owned()));

        transaction.after_commit(async move { put(&entries, &waiting, origin, message) });
    }

    /// Once the transaction commits, forgets the messages of an aggregate that are published by then.
    /// Messages that still wait are sent as before.
    pub fn forget_published_after_commit(
        &self,
        transaction: &mut Transaction,
        aggregate: &str,
        kind: &str,
    ) {
        let entries = self.entries.clone();
        let origin = Some((aggregate.to_owned(), kind.to_owned()));

        transaction.after_commit(async move {
            entries
                .lock()
                .expect("outbox lock poisoned")
                .held
                .retain(|entry| entry.published_at.is_none() || entry.origin != origin);
        });
    }

    /// The routing keys of the published messages that are still kept, in the order they were sent.
    pub fn kept_published(&self) -> Vec<String> {
        self.entries()
            .held
            .iter()
            .filter(|entry| entry.published_at.is_some())
            .map(|entry| entry.message.routing.to_string())
            .collect()
    }

    pub fn waiting_to_be_published(&self) -> usize {
        self.entries()
            .held
            .iter()
            .filter(|entry| entry.published_at.is_none())
            .count()
    }

    fn entries(&self) -> MutexGuard<'_, Entries> {
        self.entries.lock().expect("outbox lock poisoned")
    }

    fn claim(&self, at_most: i64, now: OffsetDateTime, claim: Claim) -> Vec<(i64, Message)> {
        self.entries()
            .held
            .iter_mut()
            .filter(|entry| entry.published_at.is_none())
            .filter(|entry| entry.claimed_until.is_none_or(|until| until < now))
            .take(at_most.max(0) as usize)
            .map(|entry| {
                entry.claimed_until = Some(now + CLAIM_FOR);
                entry.claim = Some(claim);

                (entry.entry, entry.message.clone())
            })
            .collect()
    }

    fn release(&self, entries: &[i64], claim: Claim) {
        for held in self.entries().held.iter_mut() {
            if held.is_held_under(entries, claim) && held.published_at.is_none() {
                held.claimed_until = None;
                held.claim = None;
            }
        }
    }

    fn mark_published(&self, entries: &[i64], claim: Claim, now: OffsetDateTime) {
        for held in self.entries().held.iter_mut() {
            if held.is_held_under(entries, claim) {
                held.published_at = Some(now);
            }
        }
    }
}

fn put(
    entries: &Mutex<Entries>,
    waiting: &Notify,
    origin: Option<(String, String)>,
    message: Message,
) {
    let mut entries = entries.lock().expect("outbox lock poisoned");
    if message.routing.carries_a_state() {
        entries.held.retain(|entry| {
            entry.published_at.is_none()
                || entry.origin != origin
                || entry.message.routing != message.routing
        });
    }
    entries.last += 1;
    let entry = entries.last;

    entries.held.push(Entry {
        entry,
        origin,
        message,
        claimed_until: None,
        claim: None,
        published_at: None,
    });
    drop(entries);

    waiting.notify_one();
}

#[async_trait]
impl Outbox for InMemoryOutbox {
    async fn enqueue_within(
        &self,
        transaction: &mut Transaction,
        origin: Origin<'_>,
        message: &Message,
    ) -> Result<(), OutboxError> {
        self.enqueue_after_commit(transaction, origin, message.clone());

        Ok(())
    }

    async fn deliver(&self, at_most: i64) -> Result<Delivered, OutboxError> {
        let claim = Claim::drawn();
        let claimed = self.claim(at_most, self.clock.now(), claim);

        let (entries, messages): (Vec<i64>, Vec<Message>) = claimed.into_iter().unzip();
        let handed = match self.publisher.publish_all(messages).await {
            Ok(()) => entries.len(),
            Err(stopped) => {
                tracing::warn!(entry = entries[stopped.at], error = %stopped.why, "an outbox entry could not be published");
                stopped.at
            }
        };
        self.mark_published(&entries[..handed], claim, self.clock.now());
        self.release(&entries[handed..], claim);

        Ok(Delivered {
            published: handed,
            refused: usize::from(handed < entries.len()),
        })
    }

    async fn delete_published(
        &self,
        before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, OutboxError> {
        let mut entries = self.entries();
        let mut gone = 0;

        entries.held.retain(|entry| {
            let stale = entry
                .published_at
                .is_some_and(|published| published < before);

            if stale && gone < at_most.max(0) as u64 {
                gone += 1;
                return false;
            }

            true
        });

        Ok(gone)
    }

    async fn delete_never_published(
        &self,
        happened_before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, OutboxError> {
        let mut entries = self.entries();
        let mut gone = 0;

        entries.held.retain(|entry| {
            let stuck = entry.published_at.is_none() && entry.message.occurred_at < happened_before;

            if stuck && gone < at_most.max(0) as u64 {
                gone += 1;
                return false;
            }

            true
        });

        Ok(gone)
    }

    async fn backlog(&self) -> Result<Backlog, OutboxError> {
        let entries = self.entries();
        let waiting: Vec<OffsetDateTime> = entries
            .held
            .iter()
            .filter(|entry| entry.published_at.is_none())
            .map(|entry| entry.message.occurred_at)
            .collect();

        Ok(Backlog {
            entries: waiting.len() as u64,
            oldest_happened_at: waiting.into_iter().min(),
        })
    }

    async fn notifications(&self) -> Result<Box<dyn Notifications>, OutboxError> {
        Ok(Box::new(Waiting(self.waiting.clone())))
    }
}

#[async_trait]
impl Notifications for Waiting {
    async fn wait(&mut self) {
        self.0.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use clock::FixedClock;
    use messaging::{FakePublisher, Message};
    use time::OffsetDateTime;
    use transactions::{InMemoryTransactions, Transactions};

    use super::InMemoryOutbox;
    use crate::outbox::Outbox;
    use crate::suite;
    use crate::suite::{Then, Workbench};

    struct InMemory(Arc<InMemoryOutbox>);

    #[async_trait]
    impl Workbench for InMemory {
        type Outbox = InMemoryOutbox;

        async fn setup(publisher: Arc<FakePublisher>, clock: Arc<FixedClock>) -> Self {
            Self(Arc::new(InMemoryOutbox::new(publisher, clock)))
        }

        fn outbox(&self) -> &InMemoryOutbox {
            &self.0
        }

        async fn enqueue(&self, messages: &[Message], then: Then) {
            let mut transaction = InMemoryTransactions::new()
                .begin()
                .await
                .expect("a transaction opens");
            for message in messages {
                self.0
                    .enqueue_within(&mut transaction, suite::from_a_scene(), message)
                    .await
                    .expect("enqueueing should succeed");
            }
            match then {
                Then::Commit => transaction.finish().await.expect("the transaction commits"),
                Then::RollBack => drop(transaction),
            }
        }

        async fn published(&self) -> Vec<bool> {
            self.0
                .entries()
                .held
                .iter()
                .map(|entry| entry.published_at.is_some())
                .collect()
        }

        async fn all_published_at(&self, when: OffsetDateTime) {
            self.0
                .entries()
                .held
                .iter_mut()
                .for_each(|entry| entry.published_at = Some(when));
        }

        async fn cleanup(self) {}
    }

    crate::outbox_conformance_tests!(InMemory);

    #[tokio::test]
    async fn a_follow_up_is_enqueued_as_an_answer_to_what_was_heard() {
        // given: an outbox
        let publisher = Arc::new(FakePublisher::default());
        let outbox: Arc<dyn Outbox> = Arc::new(InMemoryOutbox::new(
            publisher.clone(),
            Arc::new(FixedClock::new(clock::at(3_000))),
        ));
        // and: a message heard
        let heard = suite::a_link_message();

        // when: a follow-up to it is enqueued and committed
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("a transaction opens");
        outbox
            .enqueue_follow_up_within(
                &mut transaction,
                suite::from_a_scene(),
                &heard,
                "follow-up.scene.sweep",
                &["scene_1"],
                clock::at(2_500),
            )
            .await
            .expect("enqueueing should succeed");
        transaction.finish().await.expect("the transaction commits");
        outbox.deliver(10).await.expect("delivering should succeed");

        // then: what is published answers the message heard
        let [published] = publisher.heard().try_into().expect("one is published");
        assert_eq!(published.caused_by, Some(heard.id));
        assert_eq!(published.routing.to_string(), "follow-up.scene.sweep");
        assert_eq!(published.payload, serde_json::json!(["scene_1"]));
    }

    #[cfg(feature = "postgres")]
    mod through_the_dispatcher {
        use std::sync::Arc;

        use async_trait::async_trait;
        use clock::FixedClock;
        use messaging::{
            Deliveries, Failure, Handler, InProcessDispatcher, Message, PostgresDeliveries,
            RoutingKey, WithoutInbox,
        };
        use test_harness::PostgresFixture;

        use super::InMemoryOutbox;
        use crate::outbox::Outbox;
        use crate::suite;

        struct Catalogue;

        #[async_trait]
        impl Handler for Catalogue {
            const NAME: &'static str = "catalogue-scene";
            const LISTENS_TO: &'static [&'static str] = &["scene.#"];
            const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

            async fn take_in(&self, _message: &Message) -> Result<(), Failure> {
                Ok(())
            }
        }

        #[tokio::test]
        async fn a_batch_the_deliveries_refuse_stays_waiting_whole() {
            // given: deliveries kept in PostgreSQL, behind the dispatcher the relay hands over to
            let fixture = PostgresFixture::setup().await;
            let pool = fixture.create_schema("messaging").await;
            messaging::postgres::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down");
            let deliveries = Arc::new(PostgresDeliveries::new(pool));
            let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
            dispatcher.listen(Arc::new(Catalogue));
            let outbox =
                InMemoryOutbox::new(dispatcher, Arc::new(FixedClock::new(clock::at(3_000))));
            // and: three messages waiting, the second holding what PostgreSQL cannot keep
            outbox.enqueue(suite::a_link_message());
            outbox.enqueue(Message::opening(
                RoutingKey::parse("scene.idea.linked").expect("a plain key is fine"),
                serde_json::json!({ "scene": "nul\u{0}" }),
                clock::at(2_000),
            ));
            outbox.enqueue(suite::a_link_message());

            // when: the relay runs
            let delivered = outbox.deliver(10).await.expect("relaying should succeed");

            // then: none of the batch is published, so all of it is handed over again
            assert_eq!(delivered.published, 0);
            assert_eq!(
                outbox.waiting_to_be_published(),
                3,
                "a batch the deliveries kept none of must not be marked in part"
            );
            // and: none of it waits for the listener
            assert_eq!(deliveries.waiting().await.expect("counting"), 0);
            fixture.cleanup().await;
        }
    }
}
