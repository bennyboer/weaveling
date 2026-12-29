use std::collections::HashSet;

use eventsourcing::GuestId;
use feedback_core::{KnownProjectGuestLink, KnownProjectGuests};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownProjectGuests;

#[tokio::test]
async fn the_project_guests_put_back_are_told_of_mentions_as_before() {
    // given: a guest who joined and consents, and one who consents but was let go of
    let known = InMemoryKnownProjectGuests::new(InMemoryTombstones::new());
    let priya = GuestId::from("guest_priya");
    let bo = GuestId::from("guest_bo");
    let known_as_priya = KnownProjectGuestLink::from("known_priya");
    let known_as_bo = KnownProjectGuestLink::from("known_bo");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    known
        .keep_joined_guest(
            &mut transaction,
            &known_as_priya,
            &priya,
            clock::at(1_000),
            1,
        )
        .await
        .expect("keeping should succeed");
    known
        .keep_consent_to_mentions(&mut transaction, &known_as_priya, true, clock::at(1_000), 2)
        .await
        .expect("keeping should succeed");
    known
        .keep_consent_to_mentions(&mut transaction, &known_as_bo, true, clock::at(1_500), 1)
        .await
        .expect("keeping should succeed");
    known
        .let_go_of_guest(&mut transaction, &known_as_bo, &bo, clock::at(1_500), 2)
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into project guests begun anew
    let begun_anew = InMemoryKnownProjectGuests::new(InMemoryTombstones::new());
    begun_anew
        .put_back(known.held())
        .expect("the project guests read back what they wrote");

    // then: only the guest who was not let go of is told of mentions
    assert_eq!(
        begun_anew
            .told_of_mentions_among(&[priya.clone(), bo])
            .await
            .expect("reading should succeed"),
        HashSet::from([priya])
    );

    // and: they write what they were given
    assert_eq!(begun_anew.held(), known.held());
}

#[test]
fn a_consent_without_a_moment_is_unreadable() {
    // given: project guests
    let known = InMemoryKnownProjectGuests::new(InMemoryTombstones::new());

    // when: a consent known since no moment is put back
    let put_back = known.put_back(json!({
        "consents": [{
            "known": "known_priya",
            "consents": true,
            "known_since": "yesterday",
            "version": 1
        }],
        "guests": []
    }));

    // then: it is refused
    assert!(put_back.is_err());
}
