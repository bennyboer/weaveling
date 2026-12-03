use assets_core::{GuestReaders, ReadingCopyLink};
use assets_messaging::{RememberGuestReadersListener, RememberReadingCopyImagesListener};
use eventsourcing::GuestId;
use guests_contract::JOINED;
use messaging::{Listener, Message, RoutingKey};
use readings_contract::DELETED;
use serde_json::json;
use transacting::{InMemoryTransactions, Transactions};

use crate::names_heard::inboxed;
use crate::wiring::{self, THE_LOOM, Wired};

const FOR_LENA: &str = "copy_for_lena";

/// The guests telling that priya joined the copy for lena.
fn priya_joined() -> Message {
    Message::opening(
        RoutingKey::parse(JOINED).expect("a declared key"),
        json!({
            "event": {
                "version": 0,
                "name": "JOINED",
                "invitation": "guest_invitation_1",
                "subject": format!("reading_copy:{FOR_LENA}"),
                "guest_name": "Priya",
            },
            "aggregate": { "id": "guest_priya", "kind": "guest", "version": 1 },
            "agent": { "kind": "guest", "id": "guest_priya" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": THE_LOOM },
        }),
        clock::at(1_700_000_000),
    )
}

/// The readings telling that the copy for lena was deleted.
fn copy_deleted() -> Message {
    Message::opening(
        RoutingKey::parse(DELETED).expect("a declared key"),
        json!({
            "event": { "version": 1, "name": "DELETED" },
            "aggregate": { "id": FOR_LENA, "kind": "reading_copy", "version": 2 },
            "agent": { "kind": "system" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": THE_LOOM },
        }),
        clock::at(1_700_000_000),
    )
}

async fn heard(wired: &Wired, message: Message) {
    let joined = inboxed(RememberGuestReadersListener::new(wired.assets.clone()));
    let copies = inboxed(RememberReadingCopyImagesListener::new(wired.assets.clone()));
    for listener in [&joined as &dyn Listener, &copies] {
        if listener.hears(&message.routing) {
            listener
                .handle(&message)
                .await
                .expect("what is told is taken in");
        }
    }
}

async fn copy_of_priya(wired: &Wired) -> Option<ReadingCopyLink> {
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");

    wired
        .guest_readers
        .copy_of(&mut transaction, &GuestId::from("guest_priya"))
        .await
        .expect("asking should succeed")
}

#[tokio::test]
async fn a_guest_who_joined_is_kept_with_their_copy_until_it_is_deleted() {
    // given: priya joined the copy for lena
    let wired = wiring::a_workbench().await;
    heard(&wired, priya_joined()).await;
    assert_eq!(
        copy_of_priya(&wired).await,
        Some(ReadingCopyLink::from(FOR_LENA))
    );

    // when: the copy is deleted
    heard(&wired, copy_deleted()).await;

    // then: she is kept with no copy
    assert_eq!(copy_of_priya(&wired).await, None);
}

#[tokio::test]
async fn a_guest_heard_of_only_once_their_copy_is_deleted_is_kept_nowhere() {
    // given: the copy for lena deleted
    let wired = wiring::a_workbench().await;
    heard(&wired, copy_deleted()).await;

    // when: priya is heard of as joining it only now
    heard(&wired, priya_joined()).await;

    // then: she is kept with no copy
    assert_eq!(copy_of_priya(&wired).await, None);
}
