use time::Duration;

use crate::delivering;
use crate::delivering::{ATTEMPTS, CLAIM_FOR, Claim, Deliveries, Queued};
use crate::listening::{ListenerName, Woken};
use crate::message::Message;
use crate::routing::RoutingKey;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: Deliveries;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    async fn cleanup(self);
}

pub fn a_listener(named: &str) -> ListenerName {
    ListenerName::parse(named).expect("a plain name is fine")
}

pub fn a_message(routing: &str) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a plain key is fine"),
        serde_json::json!({ "nothing": "much" }),
        clock::at(1_000),
    )
}

pub async fn an_enqueued_delivery_is_claimed_when_it_is_due(deliveries: &impl Deliveries) {
    // given: a delivery enqueued for a listener
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message("idea.captured"))
        .await
        .expect("enqueuing should succeed");

    // when: what is due is claimed
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");

    // then: it is claimed for that listener, not yet attempted
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].listener, a_listener("catalogue-idea"));
    assert_eq!(claimed[0].attempts, 0);
}

pub async fn one_message_becomes_one_delivery_per_listener(deliveries: &impl Deliveries) {
    // given: one message enqueued for two listeners
    let message = a_message("idea.discarded");
    for listener in ["unpin-discarded-idea", "detach-discarded-idea"] {
        deliveries
            .enqueue(&a_listener(listener), &message)
            .await
            .expect("enqueuing should succeed");
    }

    // when: what is due is claimed for each of them
    let mut claimed = Vec::new();
    for listener in ["unpin-discarded-idea", "detach-discarded-idea"] {
        claimed.push(
            deliveries
                .claim_due(&a_listener(listener), clock::at(1_000), 16)
                .await
                .expect("claiming should succeed"),
        );
    }

    // then: each claims a delivery of its own
    assert!(
        claimed.iter().all(|own| own.len() == 1),
        "each listener has its own queue, so one failing must not redeliver to the other"
    );
    assert_eq!(claimed[0][0].listener, a_listener("unpin-discarded-idea"));
    assert_eq!(claimed[1][0].listener, a_listener("detach-discarded-idea"));
}

pub async fn a_listener_claims_none_of_another_listeners_deliveries(deliveries: &impl Deliveries) {
    // given: a delivery due for one listener
    deliveries
        .enqueue(
            &a_listener("unpin-discarded-idea"),
            &a_message("idea.discarded"),
        )
        .await
        .expect("enqueuing should succeed");

    // when: another listener claims what is due for it
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");

    // then: it claims nothing
    assert!(
        claimed.is_empty(),
        "a listener handling another's delivery is what one consumer for each listener ends"
    );
    // and: the delivery still waits for its own listener
    assert_eq!(deliveries.waiting().await.expect("counting"), 1);
}

pub async fn a_handled_delivery_is_gone(deliveries: &impl Deliveries) {
    // given: a claimed delivery
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message("idea.captured"))
        .await
        .expect("enqueuing should succeed");
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");

    // when: it is marked handled
    deliveries
        .mark_as_handled(&claimed[0])
        .await
        .expect("acking should succeed");

    // then: nothing waits
    assert_eq!(deliveries.waiting().await.expect("counting"), 0);
}

pub async fn a_claimed_delivery_is_not_handed_out_twice(deliveries: &impl Deliveries) {
    // given: a claimed delivery
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message("idea.captured"))
        .await
        .expect("enqueuing should succeed");
    deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");

    // when: what is due is claimed again
    let again = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");

    // then: it is not handed out again
    assert!(
        again.is_empty(),
        "two workers draining at once must not hand one delivery to a listener twice"
    );
}

pub async fn a_refused_delivery_waits_and_counts_the_attempt(deliveries: &impl Deliveries) {
    // given: a claimed delivery
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message("idea.captured"))
        .await
        .expect("enqueuing should succeed");
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");

    // when: it is refused until a later moment
    deliveries
        .mark_as_refused(
            &claimed[0],
            "the projection had not landed",
            clock::at(1_010),
        )
        .await
        .expect("nacking should succeed");

    // then: it is not due before then
    assert!(
        deliveries
            .claim_due(&a_listener("catalogue-idea"), clock::at(1_005), 16)
            .await
            .expect("claiming should succeed")
            .is_empty(),
        "a listener that failed because something had not landed yet needs time, not a \
         second try in the same breath"
    );

    // and: is claimed again then, its attempt counted
    let again = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_010), 16)
        .await
        .expect("claiming should succeed");

    assert_eq!(again.len(), 1);
    assert_eq!(
        again[0].attempts, 1,
        "the attempt count travels with the delivery, so a restart does not reset the budget"
    );
}

pub async fn giving_up_hands_its_announcement_to_whoever_hears_it_in_the_same_go(
    deliveries: &impl Deliveries,
) {
    // given: a claimed delivery
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message("idea.captured"))
        .await
        .expect("enqueuing should succeed");
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");
    // and: someone waiting to be woken
    let mut wakes = deliveries
        .wakes()
        .await
        .expect("asking for wake-ups is not a failure");

    // when: it is given up on, announced to the listener that keeps refusals
    let announcement = a_message(crate::GIVEN_UP);
    deliveries
        .give_up(
            &claimed[0],
            &[(a_listener("keep-refusals"), announcement.clone())],
        )
        .await
        .expect("giving up should succeed");

    // then: what waits is the announcement, for that listener alone
    let handed = deliveries
        .claim_due(&a_listener("keep-refusals"), clock::at(1_002), 16)
        .await
        .expect("claiming should succeed");
    assert_eq!(
        handed
            .iter()
            .map(|queued| &queued.message)
            .collect::<Vec<_>>(),
        vec![&announcement]
    );
    assert_eq!(deliveries.waiting().await.expect("counting"), 1);
    // and: that listener is woken for it
    let woken = tokio::time::timeout(std::time::Duration::from_secs(1), wakes.woken())
        .await
        .expect("an announcement wakes whoever waits");
    assert_eq!(woken, Woken::For(a_listener("keep-refusals")));
}

pub async fn an_enqueued_delivery_wakes_its_listener(deliveries: &impl Deliveries) {
    // given: someone waiting to be woken
    let mut wakes = deliveries
        .wakes()
        .await
        .expect("asking for wake-ups is not a failure");

    // when: a delivery is enqueued for a listener
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message("idea.captured"))
        .await
        .expect("enqueuing should succeed");

    // then: whoever waits is woken for that listener
    let woken = tokio::time::timeout(std::time::Duration::from_secs(1), wakes.woken())
        .await
        .expect("an enqueued delivery wakes whoever waits");
    assert_eq!(
        woken,
        Woken::For(a_listener("catalogue-idea")),
        "a wake-up for everyone would have each listener look for nothing"
    );
}

pub async fn a_batch_becomes_one_delivery_per_listener_and_message(deliveries: &impl Deliveries) {
    // given: two messages, the first for two listeners, the second for one of them
    let captured = a_message("idea.captured");
    let retitled = a_message("idea.retitled");

    // when: they are enqueued as one batch
    deliveries
        .enqueue_all(&[
            (a_listener("catalogue-idea"), captured.clone()),
            (a_listener("pin-idea"), captured.clone()),
            (a_listener("catalogue-idea"), retitled.clone()),
        ])
        .await
        .expect("enqueuing should succeed");

    // then: each listener claims its own, in the order of the batch
    let catalogued = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");
    let pinned = deliveries
        .claim_due(&a_listener("pin-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");
    assert_eq!(
        catalogued
            .iter()
            .map(|queued| queued.message.id)
            .collect::<Vec<_>>(),
        vec![captured.id, retitled.id],
        "a batch written out of order would let a later message overtake"
    );
    assert_eq!(
        pinned
            .iter()
            .map(|queued| queued.message.id)
            .collect::<Vec<_>>(),
        vec![captured.id]
    );
}

pub async fn a_batch_whose_message_already_waits_adds_only_what_is_new_in_order(
    deliveries: &impl Deliveries,
) {
    // given: a message already waiting for a listener, as when the relay hands it over again
    let captured = a_message("idea.captured");
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &captured)
        .await
        .expect("enqueuing should succeed");
    let retitled = a_message("idea.retitled");

    // when: a batch holding it again and a newer message is enqueued
    deliveries
        .enqueue_all(&[
            (a_listener("catalogue-idea"), captured.clone()),
            (a_listener("catalogue-idea"), retitled.clone()),
        ])
        .await
        .expect("a message enqueued again is no failure");

    // then: the listener claims each once, the waiting one first
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");
    assert_eq!(
        claimed
            .iter()
            .map(|queued| queued.message.id)
            .collect::<Vec<_>>(),
        vec![captured.id, retitled.id],
        "a batch relayed again must neither double a delivery nor let the new one overtake"
    );
}

pub async fn a_batch_keeps_what_each_message_answers(deliveries: &impl Deliveries) {
    // given: a message and one answering it
    let captured = a_message("idea.captured");
    let catalogued = captured.answering(
        RoutingKey::parse("idea.catalogued").expect("a plain key is fine"),
        serde_json::json!({ "catalogued": true }),
        clock::at(2_000),
    );

    // when: both are enqueued as one batch
    deliveries
        .enqueue_all(&[
            (a_listener("catalogue-idea"), captured.clone()),
            (a_listener("catalogue-idea"), catalogued.clone()),
        ])
        .await
        .expect("enqueuing should succeed");

    // then: each is claimed as it was handed over, what it answers and its conversation kept
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(2_000), 16)
        .await
        .expect("claiming should succeed");
    assert_eq!(
        claimed
            .into_iter()
            .map(|queued| queued.message)
            .collect::<Vec<_>>(),
        vec![captured, catalogued],
        "a listener tracing a conversation needs what each message answers"
    );
}

pub async fn a_batch_wakes_each_of_its_listeners(deliveries: &impl Deliveries) {
    // given: someone waiting to be woken
    let mut wakes = deliveries
        .wakes()
        .await
        .expect("asking for wake-ups is not a failure");

    // when: a batch for two listeners is enqueued
    deliveries
        .enqueue_all(&[
            (a_listener("catalogue-idea"), a_message("idea.captured")),
            (a_listener("pin-idea"), a_message("idea.captured")),
        ])
        .await
        .expect("enqueuing should succeed");

    // then: whoever waits is woken for each of them
    let mut woken = Vec::new();
    for _ in 0..2 {
        woken.push(
            tokio::time::timeout(std::time::Duration::from_secs(1), wakes.woken())
                .await
                .expect("an enqueued batch wakes whoever waits"),
        );
    }
    assert!(woken.contains(&Woken::For(a_listener("catalogue-idea"))));
    assert!(
        woken.contains(&Woken::For(a_listener("pin-idea"))),
        "a listener left unwoken waits for the next look, seconds later"
    );
}

fn a_delivery_never_claimed() -> Queued {
    Queued {
        id: 404,
        claim: Claim::drawn(),
        listener: a_listener("catalogue-idea"),
        message: a_message("idea.captured"),
        attempts: 0,
    }
}

pub async fn handling_something_already_gone_is_harmless(deliveries: &impl Deliveries) {
    // expect: settling a delivery that is not there succeeds
    deliveries
        .mark_as_handled(&a_delivery_never_claimed())
        .await
        .expect("acking an unknown delivery should not fail");
    deliveries
        .mark_as_refused(&a_delivery_never_claimed(), "nothing", clock::at(1_000))
        .await
        .expect("nacking an unknown delivery should not fail");
    deliveries
        .give_up(&a_delivery_never_claimed(), &[])
        .await
        .expect("giving up on an unknown delivery should not fail");
}

pub async fn the_backoff_grows_with_each_attempt(deliveries: &impl Deliveries) {
    // expect: each attempt waits longer, from under a second to over a minute
    let _ = deliveries.waiting().await;

    assert!(
        delivering::again_after(1) < Duration::seconds(1),
        "the failure we actually have is a projection a beat behind, which clears at once"
    );
    assert!(
        delivering::again_after(1) < delivering::again_after(2)
            && delivering::again_after(2) < delivering::again_after(3),
        "a listener failing for a reason that will not clear soon should be asked less often"
    );
    assert!(
        delivering::again_after(ATTEMPTS) > Duration::minutes(1),
        "the tail has to outlast a database blinking, or an outage dead-letters everything that \
         was in flight"
    );
}

pub async fn deliveries_are_claimed_in_the_order_they_were_enqueued(deliveries: &impl Deliveries) {
    // given: six messages enqueued for a listener in turn
    let mut enqueued = Vec::new();
    for nth in 0..6 {
        let message = a_message(&format!("outline.step_{nth}"));
        deliveries
            .enqueue(&a_listener("index-outline-appearances"), &message)
            .await
            .expect("enqueuing should succeed");
        enqueued.push(message.id);
    }

    // when: what is due is claimed
    let claimed: Vec<_> = deliveries
        .claim_due(
            &a_listener("index-outline-appearances"),
            clock::at(1_000),
            16,
        )
        .await
        .expect("claiming should succeed")
        .into_iter()
        .map(|queued| queued.message.id)
        .collect();

    // then: they come in the order they were enqueued
    assert_eq!(
        claimed, enqueued,
        "a listener handed a detach before the attach it undoes would end up wrong for good"
    );
}

pub async fn a_holder_whose_claim_ran_out_settles_nothing(deliveries: &impl Deliveries) {
    // given: a delivery whose first claim ran out
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message("idea.captured"))
        .await
        .expect("enqueuing should succeed");
    let stale = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");
    // and: a second claim holding it
    let holding = deliveries
        .claim_due(
            &a_listener("catalogue-idea"),
            clock::at(1_001) + CLAIM_FOR,
            16,
        )
        .await
        .expect("claiming again once the first claim ran out should succeed");

    // when: the first holder refuses it, gives up on it and handles it
    deliveries
        .mark_as_refused(&stale[0], "the first holder gave up", clock::at(1_000))
        .await
        .expect("a stale refusal is no failure");
    deliveries
        .give_up(
            &stale[0],
            &[(a_listener("keep-refusals"), a_message(crate::GIVEN_UP))],
        )
        .await
        .expect("a stale giving up is no failure");
    deliveries
        .mark_as_handled(&stale[0])
        .await
        .expect("a stale ack is no failure");

    // then: it still waits, alive and held
    assert_eq!(
        (
            deliveries.waiting().await.expect("counting"),
            deliveries
                .claim_due(
                    &a_listener("catalogue-idea"),
                    clock::at(1_002) + CLAIM_FOR,
                    16
                )
                .await
                .expect("claiming should succeed")
                .len(),
        ),
        (1, 0),
        "whoever lost the claim neither acks, refuses nor announces what another now handles"
    );
    // when: the second holder handles it
    deliveries
        .mark_as_handled(&holding[0])
        .await
        .expect("acking should succeed");
    // then: nothing waits
    assert_eq!(
        deliveries.waiting().await.expect("counting"),
        0,
        "the one holding the claim settles it"
    );
}

pub async fn a_message_queued_twice_for_a_listener_is_one_delivery(deliveries: &impl Deliveries) {
    // when: a message is enqueued twice for one listener
    let message = a_message("idea.captured");
    for _ in 0..2 {
        deliveries
            .enqueue(&a_listener("catalogue-idea"), &message)
            .await
            .expect("enqueuing a duplicate is no failure");
    }

    // then: one delivery is due
    assert_eq!(
        deliveries
            .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
            .await
            .expect("claiming should succeed")
            .len(),
        1,
        "a message relayed twice is handled once while it waits"
    );
}

#[macro_export]
macro_rules! delivery_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::deliveries::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::deliveries::suite::$case(bench.store()).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::delivery_conformance_case!(
            $workbench,
            an_enqueued_delivery_is_claimed_when_it_is_due
        );
        $crate::delivery_conformance_case!(
            $workbench,
            one_message_becomes_one_delivery_per_listener
        );
        $crate::delivery_conformance_case!(
            $workbench,
            a_listener_claims_none_of_another_listeners_deliveries
        );
        $crate::delivery_conformance_case!($workbench, an_enqueued_delivery_wakes_its_listener);
        $crate::delivery_conformance_case!(
            $workbench,
            a_batch_becomes_one_delivery_per_listener_and_message
        );
        $crate::delivery_conformance_case!($workbench, a_batch_wakes_each_of_its_listeners);
        $crate::delivery_conformance_case!(
            $workbench,
            a_batch_whose_message_already_waits_adds_only_what_is_new_in_order
        );
        $crate::delivery_conformance_case!($workbench, a_batch_keeps_what_each_message_answers);
        $crate::delivery_conformance_case!($workbench, a_handled_delivery_is_gone);
        $crate::delivery_conformance_case!($workbench, a_claimed_delivery_is_not_handed_out_twice);
        $crate::delivery_conformance_case!(
            $workbench,
            a_refused_delivery_waits_and_counts_the_attempt
        );
        $crate::delivery_conformance_case!(
            $workbench,
            giving_up_hands_its_announcement_to_whoever_hears_it_in_the_same_go
        );
        $crate::delivery_conformance_case!($workbench, handling_something_already_gone_is_harmless);
        $crate::delivery_conformance_case!($workbench, the_backoff_grows_with_each_attempt);
        $crate::delivery_conformance_case!(
            $workbench,
            deliveries_are_claimed_in_the_order_they_were_enqueued
        );
        $crate::delivery_conformance_case!(
            $workbench,
            a_holder_whose_claim_ran_out_settles_nothing
        );
        $crate::delivery_conformance_case!(
            $workbench,
            a_message_queued_twice_for_a_listener_is_one_delivery
        );
    };
}
