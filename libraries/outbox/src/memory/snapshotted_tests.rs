use std::sync::Arc;

use clock::FixedClock;
use messaging::{Claim, FakePublisher};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryOutbox;
use crate::outbox::Outbox;
use crate::suite;

fn an_outbox(publisher: Arc<FakePublisher>) -> InMemoryOutbox {
    InMemoryOutbox::new(publisher, Arc::new(FixedClock::new(clock::at(3_000))))
}

async fn enqueued(outbox: &InMemoryOutbox, routing: &str) {
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("a transaction opens");
    let mut message = suite::a_link_message();
    message.routing = messaging::RoutingKey::parse(routing).expect("a plain key is fine");
    outbox
        .enqueue_within(&mut transaction, suite::from_a_scene(), &message)
        .await
        .expect("enqueueing should succeed");
    transaction.finish().await.expect("the transaction commits");
}

#[tokio::test]
async fn the_messages_put_back_wait_and_stay_published_as_they_were() {
    // given: an outbox that published one message and holds another waiting
    let outbox = an_outbox(Arc::new(FakePublisher::default()));
    enqueued(&outbox, "scene.idea.linked").await;
    outbox
        .deliver(16)
        .await
        .expect("an outbox in memory delivers");
    enqueued(&outbox, "scene.idea.unlinked").await;

    // when: what it holds is put back into an outbox begun anew
    let publisher = Arc::new(FakePublisher::default());
    let begun_anew = an_outbox(publisher.clone());
    begun_anew
        .put_back(Snapshotted::held(&outbox))
        .expect("the outbox reads back what it wrote");

    // then: the published one is kept as published
    assert_eq!(begun_anew.kept_published(), vec!["scene.idea.linked"]);
    // and: only the waiting one is published next
    begun_anew
        .deliver(16)
        .await
        .expect("an outbox in memory delivers");
    let heard: Vec<String> = publisher
        .heard()
        .iter()
        .map(|message| message.routing.to_string())
        .collect();
    assert_eq!(heard, vec!["scene.idea.unlinked"]);
}

#[tokio::test]
async fn a_message_claimed_before_the_snapshot_waits_again_after_it() {
    // given: an outbox whose waiting message is claimed by a relay
    let outbox = an_outbox(Arc::new(FakePublisher::default()));
    enqueued(&outbox, "scene.idea.linked").await;
    let claimed = outbox.claim(16, clock::at(3_000), Claim::drawn());
    assert_eq!(claimed.len(), 1);

    // when: what it holds is put back into an outbox begun anew
    let begun_anew = an_outbox(Arc::new(FakePublisher::default()));
    begun_anew
        .put_back(Snapshotted::held(&outbox))
        .expect("the outbox reads back what it wrote");

    // then: it can be claimed at once
    assert_eq!(
        begun_anew.claim(16, clock::at(3_000), Claim::drawn()).len(),
        1
    );
}

#[tokio::test]
async fn a_message_enqueued_after_putting_back_follows_the_last_entry() {
    // given: an outbox holding two entries, put back into one begun anew
    let outbox = an_outbox(Arc::new(FakePublisher::default()));
    enqueued(&outbox, "scene.idea.linked").await;
    enqueued(&outbox, "scene.idea.unlinked").await;
    let begun_anew = an_outbox(Arc::new(FakePublisher::default()));
    begun_anew
        .put_back(Snapshotted::held(&outbox))
        .expect("the outbox reads back what it wrote");

    // when: another message is enqueued
    enqueued(&begun_anew, "scene.idea.moved").await;

    // then: its entry follows the last one put back
    let entries: Vec<i64> = begun_anew
        .entries()
        .held
        .iter()
        .map(|entry| entry.entry)
        .collect();
    assert_eq!(entries, vec![1, 2, 3]);
}

#[test]
fn what_is_not_an_outbox_is_unreadable() {
    // given: an outbox
    let outbox = an_outbox(Arc::new(FakePublisher::default()));

    // when: a list is put back
    let put_back = outbox.put_back(json!([]));

    // then: it is refused
    assert!(put_back.is_err());
}
