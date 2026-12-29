use eventsourcing::{AccountId, Agent, GuestId};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryGuestAccess;
use crate::{KnownGuestAccess, Subject};

#[tokio::test]
async fn who_was_let_in_where_is_put_back_as_it_was() {
    // given: a guest let in, an account shut out, and a guest forgotten on a scene
    let access = InMemoryGuestAccess::new(InMemoryTombstones::new());
    let scene = Subject::new("scene", "scene_1");
    let priya = Agent::Guest(GuestId::from("guest_priya"));
    let ada = Agent::Account(AccountId::from("account_ada"));
    let late = Agent::Guest(GuestId::from("guest_late"));
    let transactions = InMemoryTransactions::new();
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    access
        .let_in(&mut transaction, &priya, &scene, 1, clock::at(1_000))
        .await
        .expect("letting in should succeed");
    access
        .let_in(&mut transaction, &ada, &scene, 1, clock::at(1_000))
        .await
        .expect("letting in should succeed");
    access
        .shut_out(&mut transaction, &ada, &scene, 2, clock::at(2_000))
        .await
        .expect("shutting out should succeed");
    access
        .forget_guest(&mut transaction, &late, &scene, clock::at(3_000))
        .await
        .expect("forgetting should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into access begun anew
    let begun_anew = InMemoryGuestAccess::new(InMemoryTombstones::new());
    begun_anew
        .put_back(access.held())
        .expect("the access reads back what it wrote");

    // then: the guest is let in and the account is not
    assert!(
        begun_anew
            .lets_in(None, &priya, &scene)
            .await
            .expect("reading should succeed")
    );
    assert!(
        !begun_anew
            .lets_in(None, &ada, &scene)
            .await
            .expect("reading should succeed")
    );
    assert_eq!(
        begun_anew
            .subjects_of(&priya)
            .await
            .expect("reading should succeed"),
        vec![scene.clone()]
    );

    // and: an older word for the account still does not let it in
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    begun_anew
        .let_in(&mut transaction, &ada, &scene, 1, clock::at(4_000))
        .await
        .expect("letting in should succeed");

    // and: a word told before the guest was forgotten is still passed over
    begun_anew
        .let_in(&mut transaction, &late, &scene, 1, clock::at(2_500))
        .await
        .expect("letting in should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
    assert!(
        !begun_anew
            .lets_in(None, &ada, &scene)
            .await
            .expect("reading should succeed")
    );
    assert!(
        !begun_anew
            .lets_in(None, &late, &scene)
            .await
            .expect("reading should succeed")
    );
}

#[test]
fn what_is_not_guest_access_is_unreadable() {
    // given: guest access
    let access = InMemoryGuestAccess::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = access.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn a_kind_of_guest_that_is_none_is_unreadable() {
    // given: guest access
    let access = InMemoryGuestAccess::new(InMemoryTombstones::new());

    // when: a word for someone neither guest nor account is put back
    let put_back = access.put_back(json!({
        "words": [{
            "subject_kind": "scene",
            "subject_id": "scene_1",
            "guest_kind": "system",
            "guest_id": "system",
            "version": 1,
            "let_in": true
        }],
        "forgotten": []
    }));

    // then: it is refused, naming the kind
    let refused = put_back.expect_err("an unknown kind of guest is refused");
    assert!(refused.why.contains("system"));
}
