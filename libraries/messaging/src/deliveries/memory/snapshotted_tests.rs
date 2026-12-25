use serde_json::json;
use snapshots::Snapshotted;

use super::InMemoryDeliveries;
use crate::deliveries::suite;
use crate::delivering::Deliveries;

#[tokio::test]
async fn the_deliveries_put_back_are_due_as_they_were_with_their_attempts() {
    // given: two deliveries, one refused once and due again later
    let deliveries = InMemoryDeliveries::new();
    let captured = suite::a_message("idea.captured");
    deliveries
        .enqueue(&suite::a_listener("catalogue-idea"), &captured)
        .await
        .expect("enqueuing should succeed");
    deliveries
        .enqueue(&suite::a_listener("pin-idea"), &captured)
        .await
        .expect("enqueuing should succeed");
    let refused = deliveries
        .claim_due(&suite::a_listener("pin-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");
    deliveries
        .mark_as_refused(&refused[0], "not yet", clock::at(5_000))
        .await
        .expect("refusing should succeed");

    // when: what they hold is put back into deliveries begun anew
    let begun_anew = InMemoryDeliveries::new();
    begun_anew
        .put_back(deliveries.held())
        .expect("the deliveries read back what they wrote");

    // then: the first is due at once
    let due = begun_anew
        .claim_due(&suite::a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].message, captured);
    // and: the refused one only once it is due again, counting its attempt
    assert!(
        begun_anew
            .claim_due(&suite::a_listener("pin-idea"), clock::at(4_000), 16)
            .await
            .expect("claiming should succeed")
            .is_empty()
    );
    let again = begun_anew
        .claim_due(&suite::a_listener("pin-idea"), clock::at(5_000), 16)
        .await
        .expect("claiming should succeed");
    assert_eq!(again[0].attempts, 1);
}

#[tokio::test]
async fn a_delivery_claimed_before_the_snapshot_is_due_again_after_it() {
    // given: a delivery claimed by a consumer
    let deliveries = InMemoryDeliveries::new();
    deliveries
        .enqueue(
            &suite::a_listener("catalogue-idea"),
            &suite::a_message("idea.captured"),
        )
        .await
        .expect("enqueuing should succeed");
    deliveries
        .claim_due(&suite::a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");

    // when: what they hold is put back into deliveries begun anew
    let begun_anew = InMemoryDeliveries::new();
    begun_anew
        .put_back(deliveries.held())
        .expect("the deliveries read back what they wrote");

    // then: it can be claimed at once
    assert_eq!(
        begun_anew
            .claim_due(&suite::a_listener("catalogue-idea"), clock::at(1_000), 16)
            .await
            .expect("claiming should succeed")
            .len(),
        1
    );
}

#[test]
fn a_delivery_for_a_listener_no_one_can_be_named_is_unreadable() {
    // given: deliveries written for a malformed listener
    let deliveries = InMemoryDeliveries::new();
    let mut held = deliveries.held();
    held["deliveries"] = json!([{
        "id": 1,
        "listener": "Not A Name",
        "message": suite::a_message("idea.captured"),
        "attempts": 0,
        "due_at": "2026-12-25T10:00:00Z",
    }]);

    // when: they are put back
    let put_back = InMemoryDeliveries::new().put_back(held);

    // then: they are refused, naming the listener
    let unreadable = put_back.expect_err("a malformed listener cannot be read back");
    assert!(unreadable.why.contains("Not A Name"), "{}", unreadable.why);
}
