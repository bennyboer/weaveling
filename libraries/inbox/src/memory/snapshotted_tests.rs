use std::sync::Arc;

use clock::FixedClock;
use messaging::{ListenerName, MessageId};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryInbox;
use crate::Inbox;

fn an_inbox() -> InMemoryInbox {
    InMemoryInbox::new(Arc::new(FixedClock::new(clock::at(1_000))))
}

#[tokio::test]
async fn a_message_heard_before_the_snapshot_is_heard_before_after_it() {
    // given: a listener that heard a message
    let inbox = an_inbox();
    let listener = ListenerName::parse("catalogue-idea").expect("a plain name is fine");
    let message = MessageId::generate(clock::at(1_000));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    assert!(
        !inbox
            .heard_before(&mut transaction, &listener, message)
            .await
            .expect("hearing should succeed")
    );
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into an inbox begun anew
    let begun_anew = an_inbox();
    begun_anew
        .put_back(inbox.held())
        .expect("the inbox reads back what it wrote");

    // then: the message counts as heard before
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    assert!(
        begun_anew
            .heard_before(&mut transaction, &listener, message)
            .await
            .expect("hearing should succeed")
    );
}

#[test]
fn a_message_heard_by_a_listener_no_one_can_be_named_is_unreadable() {
    // given: an inbox
    let inbox = an_inbox();

    // when: a message heard by a malformed listener is put back
    let put_back = inbox.put_back(json!([{
        "listener": "Not A Name",
        "message": MessageId::generate(clock::at(1_000)),
        "heard_at": "2026-12-25T10:00:00Z",
    }]));

    // then: it is refused, naming the listener
    let unreadable = put_back.expect_err("a malformed listener cannot be read back");
    assert!(unreadable.why.contains("Not A Name"), "{}", unreadable.why);
}
