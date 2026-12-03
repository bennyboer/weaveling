use std::collections::HashMap;
use std::sync::Arc;

use access::{InMemoryAccess, KeptAccess};
use clock::FixedClock;
use eventsourcing::{GuestId, InMemoryEventStore};
use feedback_catalog::{
    InMemoryAccountNameCatalog, InMemoryFeedbackCatalog, InMemoryGuestCatalog,
    InMemoryReadingCopyCatalog,
};
use feedback_core::{
    FeedbackCore, GuestCatalog, JoinedGuest, NobodyFollows, ReadingCopyLink, Subject,
};
use feedback_messaging::RememberGuestsListener;
use guests_contract::{JOINED, RENAMED};
use inbox::{InMemoryInbox, Inboxed};
use messaging::{Listener, Message, RoutingKey};
use serde_json::{Value, json};
use transacting::InMemoryTransactions;

const FOR_LENA: &str = "copy_for_lena";

/// The feedback, and the guests it keeps.
fn feedback_keeping_guests() -> (FeedbackCore, Arc<InMemoryGuestCatalog>, impl Listener) {
    let clock = Arc::new(FixedClock::new(clock::at(1_700_000_000)));
    let transactions = Arc::new(InMemoryTransactions::new());
    let access = KeptAccess::new(Arc::new(InMemoryAccess::new()));
    let guests = Arc::new(InMemoryGuestCatalog::new());
    let feedback = FeedbackCore::new(
        Arc::new(InMemoryEventStore::new()),
        Arc::new(InMemoryFeedbackCatalog::new()),
        Arc::new(InMemoryReadingCopyCatalog::new()),
        Arc::new(InMemoryAccountNameCatalog::new()),
        guests.clone(),
        Arc::new(NobodyFollows),
        transactions.clone(),
        access.clone(),
        Arc::new(access),
        clock.clone(),
    );
    let listener = Inboxed::new(
        RememberGuestsListener::new(feedback.clone()),
        transactions,
        Arc::new(InMemoryInbox::new(clock)),
    );

    (feedback, guests, listener)
}

/// The guests telling of priya, at a version of her.
fn told_of_priya(routing: &str, version: u64, event: Value) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a declared key"),
        json!({
            "event": event,
            "aggregate": { "id": "guest_priya", "kind": "guest", "version": version },
            "agent": { "kind": "guest", "id": "guest_priya" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": "project_loom" },
        }),
        clock::at(1_700_000_000),
    )
}

fn priya_joined() -> Message {
    told_of_priya(
        JOINED,
        1,
        json!({
            "version": 0,
            "name": "JOINED",
            "invitation": "guest_invitation_1",
            "subject": format!("reading_copy:{FOR_LENA}"),
            "guest_name": "Priya",
        }),
    )
}

fn priya_renamed() -> Message {
    told_of_priya(
        RENAMED,
        2,
        json!({ "version": 1, "name": "RENAMED", "guest_name": "Priya R." }),
    )
}

async fn priya_known(guests: &InMemoryGuestCatalog) -> Option<JoinedGuest> {
    let priya = GuestId::from("guest_priya");
    let mut known: HashMap<GuestId, JoinedGuest> = guests
        .guests(std::slice::from_ref(&priya))
        .await
        .expect("asking should succeed");

    known.remove(&priya)
}

#[tokio::test]
async fn a_guest_who_joined_is_kept_under_the_name_they_go_by_until_their_copy_is_deleted() {
    // given: the feedback hearing of guests
    let (feedback, guests, listener) = feedback_keeping_guests();

    // when: priya joins the copy for lena, and is renamed
    for told in [priya_joined(), priya_renamed()] {
        listener
            .handle(&told)
            .await
            .expect("what the guests tell is taken in");
    }

    // then: she is kept with the copy she joined, as her subject, under the name she goes by
    assert_eq!(
        priya_known(&guests).await,
        Some(JoinedGuest {
            subject: Subject::ReadingCopy(ReadingCopyLink::from(FOR_LENA)),
            name: "Priya R.".to_owned(),
        })
    );

    // when: the copy is deleted, and her joining is heard once more, late
    feedback
        .reading_copy_deleted(
            None,
            &ReadingCopyLink::from(FOR_LENA),
            clock::at(1_700_000_100),
        )
        .await
        .expect("forgetting the copy should succeed");
    listener
        .handle(&priya_joined())
        .await
        .expect("what the guests tell is taken in");

    // then: she is kept nowhere
    assert_eq!(priya_known(&guests).await, None);
}
