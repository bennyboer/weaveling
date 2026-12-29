use std::collections::HashMap;

use eventsourcing::GuestId;
use feedback_core::KnownGuests;
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownGuests;

#[tokio::test]
async fn the_guest_names_put_back_are_those_the_guests_went_by_at_their_version() {
    // given: the names of two guests kept
    let names = InMemoryKnownGuests::new(InMemoryTombstones::new());
    let priya = GuestId::from("guest_priya");
    let bo = GuestId::from("guest_bo");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    names
        .keep_name(&mut transaction, &priya, "Priya", 3)
        .await
        .expect("keeping should succeed");
    names
        .keep_name(&mut transaction, &bo, "Bo", 1)
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into names begun anew
    let begun_anew = InMemoryKnownGuests::new(InMemoryTombstones::new());
    begun_anew
        .put_back(names.held())
        .expect("the names read back what they wrote");

    // then: each guest goes by the same name
    assert_eq!(
        begun_anew
            .names_of(&[priya.clone(), bo.clone()])
            .await
            .expect("reading should succeed"),
        HashMap::from([(priya.clone(), "Priya".to_owned()), (bo, "Bo".to_owned())])
    );

    // and: an older name is still not kept over the one put back
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    begun_anew
        .keep_name(&mut transaction, &priya, "An older name", 2)
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
    assert_eq!(begun_anew.held(), names.held());
}

#[test]
fn a_name_without_a_version_is_unreadable() {
    // given: guest names
    let names = InMemoryKnownGuests::new(InMemoryTombstones::new());

    // when: a name without a version is put back
    let put_back = names.put_back(json!([{ "guest": "guest_priya", "name": "Priya" }]));

    // then: it is refused
    assert!(put_back.is_err());
}
