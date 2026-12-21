use serde_json::Value;
use time::Duration;

use crate::delivering;
use crate::delivering::{
    ATTEMPTS, CLAIM_FOR, Claim, DeadLetter, DeadLetterFilter, DeadLettersSummary, Deliveries,
    Queued,
};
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

pub async fn a_delivery_given_up_on_becomes_a_dead_letter(deliveries: &impl Deliveries) {
    // given: a claimed delivery
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message("idea.captured"))
        .await
        .expect("enqueuing should succeed");
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");

    // when: it is given up on
    deliveries
        .give_up(&claimed[0], "it refused five times", clock::at(1_001), &[])
        .await
        .expect("dead-lettering should succeed");

    // then: nothing waits
    assert_eq!(deliveries.waiting().await.expect("counting"), 0);
    // and: it is a dead letter saying for whom, why and when, not yet acknowledged
    let dead = deliveries
        .dead_letters()
        .await
        .expect("reading the dead letters should succeed");
    assert_eq!(dead.len(), 1);
    assert_eq!(dead[0].listener, a_listener("catalogue-idea"));
    assert_eq!(dead[0].why, "it refused five times");
    assert_eq!(
        dead[0].given_up_at,
        clock::at(1_001),
        "an author told something was refused needs to know when, to tell it from what they did since"
    );
    assert_eq!(dead[0].acknowledged_at, None);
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
            "it refused five times",
            clock::at(1_001),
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

async fn a_dead_letter(deliveries: &impl Deliveries, routing: &str) -> DeadLetter {
    deliveries
        .enqueue(&a_listener("catalogue-idea"), &a_message(routing))
        .await
        .expect("enqueuing should succeed");
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(1_000), 16)
        .await
        .expect("claiming should succeed");
    deliveries
        .give_up(&claimed[0], "it refused five times", clock::at(1_001), &[])
        .await
        .expect("dead-lettering should succeed");

    deliveries
        .dead_letters()
        .await
        .expect("reading the dead letters should succeed")
        .into_iter()
        .find(|dead| dead.message.routing.to_string() == routing)
        .expect("the message given up on is a dead letter")
}

pub async fn a_retried_dead_letter_is_delivered_afresh(deliveries: &impl Deliveries) {
    // given: a dead letter
    let dead = a_dead_letter(deliveries, "idea.captured").await;

    // when: it is retried for a later moment
    deliveries
        .retry(dead.id, clock::at(2_000))
        .await
        .expect("retrying should succeed");

    // then: it is no dead letter any more
    assert!(
        deliveries
            .dead_letters()
            .await
            .expect("reading the dead letters should succeed")
            .is_empty(),
        "a retried message is offered again, not kept beside its new delivery"
    );
    // and: it is not due before that moment
    assert!(
        deliveries
            .claim_due(&a_listener("catalogue-idea"), clock::at(1_999), 16)
            .await
            .expect("claiming should succeed")
            .is_empty()
    );
    // and: then it is delivered afresh to its listener
    let again = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(2_000), 16)
        .await
        .expect("claiming should succeed");
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].listener, dead.listener);
    assert_eq!(again[0].message, dead.message);
    assert_eq!(
        again[0].attempts, 0,
        "a retry gets the whole budget, or a message refused until it died would die again on its \
         first refusal"
    );
}

pub async fn a_retried_dead_letter_wakes_whoever_is_waiting(deliveries: &impl Deliveries) {
    // given: a dead letter
    let dead = a_dead_letter(deliveries, "idea.captured").await;
    // and: someone waiting to be woken
    let mut wakes = deliveries
        .wakes()
        .await
        .expect("asking for wake-ups is not a failure");

    // when: it is retried
    deliveries
        .retry(dead.id, clock::at(2_000))
        .await
        .expect("retrying should succeed");
    // then: whoever waits is woken
    let woken = tokio::time::timeout(std::time::Duration::from_secs(1), wakes.woken()).await;

    assert!(
        woken.is_ok(),
        "the author pressed Try again and is watching, so it has to go now rather than at the next poll"
    );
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

pub async fn an_acknowledged_dead_letter_is_kept_and_marked(deliveries: &impl Deliveries) {
    // given: two dead letters
    let acknowledged = a_dead_letter(deliveries, "idea.captured").await;
    let untouched = a_dead_letter(deliveries, "idea.retitled").await;

    // when: one is acknowledged
    deliveries
        .acknowledge(acknowledged.id, clock::at(3_000))
        .await
        .expect("acknowledging should succeed");

    // then: both are kept, that one marked acknowledged
    let dead = deliveries
        .dead_letters()
        .await
        .expect("reading the dead letters should succeed");
    assert_eq!(
        dead,
        vec![
            DeadLetter {
                acknowledged_at: Some(clock::at(3_000)),
                ..acknowledged
            },
            untouched,
        ],
        "acknowledging only quiets the alarm; the message stays, to be retried or repaired later, \
         since nothing can rebuild what a listener never saw"
    );
    // and: nothing waits
    assert_eq!(deliveries.waiting().await.expect("counting"), 0);
}

pub async fn a_dead_letter_too_old_to_try_again_is_forgotten_whole_once_acknowledged_and_else_what_it_told(
    deliveries: &impl Deliveries,
) {
    // given: two dead letters whose message happened long ago, one of them acknowledged, and one whose message happened lately
    for (routing, occurred) in [
        ("account.signed.up", 1_000),
        ("account.email.verified", 1_500),
        ("idea.captured", 5_000),
    ] {
        deliveries
            .enqueue(
                &a_listener("catalogue-idea"),
                &Message::opening(
                    RoutingKey::parse(routing).expect("a plain key is fine"),
                    serde_json::json!({ "name": "Ada", "email": "ada@example.com" }),
                    clock::at(occurred),
                ),
            )
            .await
            .expect("enqueuing should succeed");
    }
    let claimed = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(6_000), 16)
        .await
        .expect("claiming should succeed");
    for queued in &claimed {
        deliveries
            .give_up(queued, "it refused five times", clock::at(6_001), &[])
            .await
            .expect("dead-lettering should succeed");
    }
    let acknowledged = deliveries
        .dead_letters()
        .await
        .expect("reading the dead letters should succeed")
        .into_iter()
        .find(|dead| dead.message.routing.to_string() == "account.email.verified")
        .expect("the message given up on is a dead letter");
    deliveries
        .acknowledge(acknowledged.id, clock::at(6_002))
        .await
        .expect("acknowledging should succeed");
    let before = deliveries
        .dead_letters()
        .await
        .expect("reading the dead letters should succeed");

    // when: those whose message happened before a moment between are forgotten, twice
    let forgotten = [
        deliveries
            .forget_old_dead_letters(clock::at(3_000), 10)
            .await
            .expect("forgetting should succeed"),
        deliveries
            .forget_old_dead_letters(clock::at(3_000), 10)
            .await
            .expect("forgetting should succeed"),
    ];

    // then: the old ones are forgotten, once
    assert_eq!(forgotten, [2, 0]);
    let after = deliveries
        .dead_letters()
        .await
        .expect("reading the dead letters should succeed");
    let told = |dead: &[DeadLetter], routing: &str| {
        dead.iter()
            .find(|letter| letter.message.routing.to_string() == routing)
            .cloned()
            .expect("the letter is kept")
    };
    let old = told(&before, "account.signed.up");
    assert_eq!(
        told(&after, "account.signed.up"),
        DeadLetter {
            message: Message {
                payload: Value::Null,
                ..old.message
            },
            ..old
        },
        "the letter is kept, to read why it was refused, but no longer what it told"
    );
    // and: the one acknowledged is gone whole
    assert!(
        after
            .iter()
            .all(|dead| dead.message.routing.to_string() != "account.email.verified"),
        "an alarm heard and too old to act on has nothing left to tell"
    );
    // and: the young one is as it was
    assert_eq!(
        told(&after, "idea.captured"),
        told(&before, "idea.captured")
    );
}

pub async fn acknowledging_again_keeps_the_first_moment(deliveries: &impl Deliveries) {
    // given: a dead letter
    let dead = a_dead_letter(deliveries, "idea.captured").await;

    // when: it is acknowledged twice
    deliveries
        .acknowledge(dead.id, clock::at(3_000))
        .await
        .expect("acknowledging should succeed");
    deliveries
        .acknowledge(dead.id, clock::at(4_000))
        .await
        .expect("acknowledging again should succeed");

    // then: it keeps the first moment
    let acknowledged = deliveries
        .dead_letters()
        .await
        .expect("reading the dead letters should succeed");
    assert_eq!(acknowledged[0].acknowledged_at, Some(clock::at(3_000)));
}

pub async fn an_acknowledged_dead_letter_can_still_be_retried(deliveries: &impl Deliveries) {
    // given: an acknowledged dead letter
    let dead = a_dead_letter(deliveries, "idea.captured").await;
    deliveries
        .acknowledge(dead.id, clock::at(3_000))
        .await
        .expect("acknowledging should succeed");

    // when: it is retried
    deliveries
        .retry(dead.id, clock::at(4_000))
        .await
        .expect("retrying should succeed");

    // then: it is no dead letter any more
    assert!(
        deliveries
            .dead_letters()
            .await
            .expect("reading the dead letters should succeed")
            .is_empty()
    );
    // and: it is delivered again
    assert_eq!(
        deliveries
            .claim_due(&a_listener("catalogue-idea"), clock::at(4_000), 16)
            .await
            .expect("claiming should succeed")
            .len(),
        1
    );
}

pub async fn retrying_one_dead_letter_leaves_the_others(deliveries: &impl Deliveries) {
    // given: two dead letters
    let kept = a_dead_letter(deliveries, "idea.captured").await;
    let retried = a_dead_letter(deliveries, "idea.retitled").await;

    // when: one is retried
    deliveries
        .retry(retried.id, clock::at(2_000))
        .await
        .expect("retrying should succeed");

    // then: the other stays a dead letter
    assert_eq!(
        deliveries
            .dead_letters()
            .await
            .expect("reading the dead letters should succeed"),
        vec![kept]
    );
    // and: one delivery waits
    assert_eq!(deliveries.waiting().await.expect("counting"), 1);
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
    // expect: settling a delivery or dead letter that is not there succeeds
    deliveries
        .mark_as_handled(&a_delivery_never_claimed())
        .await
        .expect("acking an unknown delivery should not fail");
    deliveries
        .mark_as_refused(&a_delivery_never_claimed(), "nothing", clock::at(1_000))
        .await
        .expect("nacking an unknown delivery should not fail");
    deliveries
        .give_up(
            &a_delivery_never_claimed(),
            "nothing",
            clock::at(1_000),
            &[],
        )
        .await
        .expect("dead-lettering an unknown delivery should not fail");
    deliveries
        .retry(404, clock::at(1_000))
        .await
        .expect("retrying twice, as a double click does, should not fail");
    deliveries
        .acknowledge(404, clock::at(1_000))
        .await
        .expect("acknowledging an unknown dead letter should not fail");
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
            "the first holder gave up",
            clock::at(1_000),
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
                .dead_letters()
                .await
                .expect("reading the dead letters should succeed")
                .len(),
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
        (1, 0, 0),
        "whoever lost the claim neither acks, refuses, buries nor announces what another now handles"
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

pub async fn a_dead_letter_retried_while_its_message_waits_again_stays_one_delivery(
    deliveries: &impl Deliveries,
) {
    // given: a dead letter
    let dead = a_dead_letter(deliveries, "idea.captured").await;
    // and: its message enqueued again
    deliveries
        .enqueue(&dead.listener, &dead.message)
        .await
        .expect("enqueuing should succeed");

    // when: it is retried
    deliveries
        .retry(dead.id, clock::at(2_000))
        .await
        .expect("retrying should succeed");

    // then: one delivery waits
    assert_eq!(deliveries.waiting().await.expect("counting"), 1);
    // and: no dead letter is left
    assert!(
        deliveries
            .dead_letters()
            .await
            .expect("reading the dead letters should succeed")
            .is_empty()
    );
}

async fn refused_by(
    deliveries: &impl Deliveries,
    listener: &str,
    routing: &str,
    occurred: i64,
) -> DeadLetter {
    let message = Message::opening(
        RoutingKey::parse(routing).expect("a plain key is fine"),
        serde_json::json!({ "nothing": "much" }),
        clock::at(occurred),
    );
    deliveries
        .enqueue(&a_listener(listener), &message)
        .await
        .expect("enqueuing should succeed");
    let claimed = deliveries
        .claim_due(&a_listener(listener), clock::at(occurred), 16)
        .await
        .expect("claiming should succeed");
    deliveries
        .give_up(
            &claimed[0],
            "it refused five times",
            clock::at(occurred + 1),
            &[],
        )
        .await
        .expect("dead-lettering should succeed");

    deliveries
        .dead_letters()
        .await
        .expect("reading the dead letters should succeed")
        .into_iter()
        .find(|dead| dead.message.id == message.id)
        .expect("the message given up on is a dead letter")
}

fn of_every_listener() -> DeadLetterFilter {
    DeadLetterFilter::default()
}

fn of(listener: &str) -> DeadLetterFilter {
    DeadLetterFilter {
        listener: Some(a_listener(listener)),
        acknowledged_too: false,
    }
}

fn ids(letters: &[DeadLetter]) -> Vec<i64> {
    letters.iter().map(|dead| dead.id).collect()
}

pub async fn dead_letters_are_found_newest_first_as_many_as_asked_for(
    deliveries: &impl Deliveries,
) {
    // given: three dead letters
    refused_by(deliveries, "catalogue-idea", "idea.captured", 1_000).await;
    let second = refused_by(deliveries, "catalogue-idea", "idea.retitled", 1_010).await;
    let third = refused_by(deliveries, "catalogue-idea", "idea.dropped", 1_020).await;

    // when: two are asked for
    let found = deliveries
        .dead_letters_found(&of_every_listener(), clock::at(2_000), 2)
        .await
        .expect("finding the dead letters should succeed");

    // then: the two newest come, the newest first
    assert_eq!(
        ids(&found.letters),
        vec![third.id, second.id],
        "an operator looks at what failed last first"
    );
    assert_eq!(found.letters[0], third);
    // and: all three are counted
    assert_eq!(found.matching, 3);
}

pub async fn dead_letters_are_found_by_listener_with_every_listener_counted(
    deliveries: &impl Deliveries,
) {
    // given: two dead letters of one listener and one of another
    let idea = refused_by(deliveries, "catalogue-idea", "idea.captured", 1_000).await;
    refused_by(deliveries, "note-feedback", "feedback.given", 1_010).await;
    let retitled = refused_by(deliveries, "catalogue-idea", "idea.retitled", 1_020).await;

    // when: those of the first listener are asked for
    let found = deliveries
        .dead_letters_found(&of("catalogue-idea"), clock::at(2_000), 20)
        .await
        .expect("finding the dead letters should succeed");

    // then: only its own come and are counted
    assert_eq!(ids(&found.letters), vec![retitled.id, idea.id]);
    assert_eq!(found.matching, 2);
    // and: every listener is counted, the most refused first, to pick another
    assert_eq!(
        found.listeners,
        vec![
            (a_listener("catalogue-idea"), 2),
            (a_listener("note-feedback"), 1)
        ]
    );
}

pub async fn acknowledged_dead_letters_are_found_only_when_asked_for(deliveries: &impl Deliveries) {
    // given: two dead letters, one of them acknowledged
    let kept = refused_by(deliveries, "catalogue-idea", "idea.captured", 1_000).await;
    let acknowledged = refused_by(deliveries, "note-feedback", "feedback.given", 1_010).await;
    deliveries
        .acknowledge(acknowledged.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");

    // when: the dead letters are found
    let found = deliveries
        .dead_letters_found(&of_every_listener(), clock::at(2_000), 20)
        .await
        .expect("finding the dead letters should succeed");

    // then: the acknowledged one is neither shown nor counted
    assert_eq!(ids(&found.letters), vec![kept.id]);
    assert_eq!(found.matching, 1);
    assert_eq!(found.listeners, vec![(a_listener("catalogue-idea"), 1)]);

    // when: the acknowledged are asked for too
    let all = deliveries
        .dead_letters_found(
            &DeadLetterFilter {
                listener: None,
                acknowledged_too: true,
            },
            clock::at(2_000),
            20,
        )
        .await
        .expect("finding the dead letters should succeed");

    // then: both come and are counted
    assert_eq!(ids(&all.letters), vec![acknowledged.id, kept.id]);
    assert_eq!(all.matching, 2);
    assert_eq!(all.listeners.len(), 2);
}

pub async fn dead_letters_found_count_those_too_old_to_try_again(deliveries: &impl Deliveries) {
    // given: a dead letter whose message happened long ago and one whose message happened lately
    refused_by(deliveries, "catalogue-idea", "idea.captured", 1_000).await;
    refused_by(deliveries, "catalogue-idea", "idea.retitled", 20_000).await;

    // when: they are found a month after the first
    let found = deliveries
        .dead_letters_found(
            &of_every_listener(),
            clock::at(10_000) + delivering::RETRIABLE_FOR,
            20,
        )
        .await
        .expect("finding the dead letters should succeed");

    // then: both match and one of them is too old
    assert_eq!(found.matching, 2);
    assert_eq!(
        found.too_old, 1,
        "trying all again leaves what is too old, so the operator is told how many stay"
    );
}

pub async fn the_dead_letters_summary_say_whether_any_and_the_newest_not_acknowledged(
    deliveries: &impl Deliveries,
) {
    // given: no dead letters
    // expect: the summary says there are none
    assert_eq!(
        deliveries
            .dead_letters_summary()
            .await
            .expect("glancing should succeed"),
        DeadLettersSummary {
            any: false,
            newest_not_acknowledged: None,
        }
    );

    // given: two dead letters, the newer acknowledged
    let older = refused_by(deliveries, "catalogue-idea", "idea.captured", 1_000).await;
    let newer = refused_by(deliveries, "catalogue-idea", "idea.retitled", 1_010).await;
    deliveries
        .acknowledge(newer.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");

    // expect: the summary says there are some, the older the newest not acknowledged
    assert_eq!(
        deliveries
            .dead_letters_summary()
            .await
            .expect("glancing should succeed"),
        DeadLettersSummary {
            any: true,
            newest_not_acknowledged: Some(older.id),
        }
    );

    // given: the older acknowledged too
    deliveries
        .acknowledge(older.id, clock::at(1_600))
        .await
        .expect("acknowledging should succeed");

    // expect: the summary says there are some, but none to raise the alarm for
    assert_eq!(
        deliveries
            .dead_letters_summary()
            .await
            .expect("glancing should succeed"),
        DeadLettersSummary {
            any: true,
            newest_not_acknowledged: None,
        }
    );
}

pub async fn trying_all_again_delivers_what_the_filter_matches_oldest_first(
    deliveries: &impl Deliveries,
) {
    // given: two dead letters of one listener and one of another
    let captured = refused_by(deliveries, "catalogue-idea", "idea.captured", 1_000).await;
    let other = refused_by(deliveries, "note-feedback", "feedback.given", 1_010).await;
    let retitled = refused_by(deliveries, "catalogue-idea", "idea.retitled", 1_020).await;

    // when: all of the first listener are tried again
    deliveries
        .retry_all(&of("catalogue-idea"), clock::at(2_000))
        .await
        .expect("trying all again should succeed");

    // then: only the other listener's stays a dead letter
    assert_eq!(
        deliveries
            .dead_letters()
            .await
            .expect("reading the dead letters should succeed"),
        vec![other]
    );
    // and: the first listener is handed both afresh, the oldest first
    let again = deliveries
        .claim_due(&a_listener("catalogue-idea"), clock::at(2_000), 16)
        .await
        .expect("claiming should succeed");
    assert_eq!(
        again
            .iter()
            .map(|queued| queued.message.id)
            .collect::<Vec<_>>(),
        vec![captured.message.id, retitled.message.id],
        "what was refused first is handled first, as it was meant to be"
    );
    assert!(again.iter().all(|queued| queued.attempts == 0));
}

pub async fn trying_all_again_leaves_what_is_too_old_and_the_acknowledged_unless_asked_for(
    deliveries: &impl Deliveries,
) {
    // given: a dead letter too old to try again, an acknowledged one and one neither
    let old = refused_by(deliveries, "catalogue-idea", "idea.captured", 1_000).await;
    let acknowledged = refused_by(deliveries, "catalogue-idea", "idea.retitled", 20_000).await;
    deliveries
        .acknowledge(acknowledged.id, clock::at(20_500))
        .await
        .expect("acknowledging should succeed");
    refused_by(deliveries, "catalogue-idea", "idea.dropped", 21_000).await;
    let now = clock::at(10_000) + delivering::RETRIABLE_FOR;

    // when: all are tried again
    deliveries
        .retry_all(&of_every_listener(), now)
        .await
        .expect("trying all again should succeed");

    // then: the old and the acknowledged stay dead letters
    assert_eq!(
        ids(&deliveries
            .dead_letters()
            .await
            .expect("reading the dead letters should succeed")),
        vec![old.id, acknowledged.id]
    );
    assert_eq!(deliveries.waiting().await.expect("counting"), 1);

    // when: all are tried again, the acknowledged too
    deliveries
        .retry_all(
            &DeadLetterFilter {
                listener: None,
                acknowledged_too: true,
            },
            now,
        )
        .await
        .expect("trying all again should succeed");

    // then: only the old one stays
    assert_eq!(
        ids(&deliveries
            .dead_letters()
            .await
            .expect("reading the dead letters should succeed")),
        vec![old.id],
        "a message this old may be about what is gone for good"
    );
    assert_eq!(deliveries.waiting().await.expect("counting"), 2);
}

pub async fn trying_all_again_wakes_whoever_is_waiting(deliveries: &impl Deliveries) {
    // given: a dead letter
    refused_by(deliveries, "catalogue-idea", "idea.captured", 1_000).await;
    // and: someone waiting to be woken
    let mut wakes = deliveries
        .wakes()
        .await
        .expect("asking for wake-ups is not a failure");

    // when: all are tried again
    deliveries
        .retry_all(&of_every_listener(), clock::at(2_000))
        .await
        .expect("trying all again should succeed");

    // then: whoever waits is woken
    let woken = tokio::time::timeout(std::time::Duration::from_secs(1), wakes.woken()).await;
    assert!(woken.is_ok());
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
            a_delivery_given_up_on_becomes_a_dead_letter
        );
        $crate::delivery_conformance_case!(
            $workbench,
            giving_up_hands_its_announcement_to_whoever_hears_it_in_the_same_go
        );
        $crate::delivery_conformance_case!($workbench, a_retried_dead_letter_is_delivered_afresh);
        $crate::delivery_conformance_case!(
            $workbench,
            a_dead_letter_too_old_to_try_again_is_forgotten_whole_once_acknowledged_and_else_what_it_told
        );
        $crate::delivery_conformance_case!(
            $workbench,
            a_retried_dead_letter_wakes_whoever_is_waiting
        );
        $crate::delivery_conformance_case!(
            $workbench,
            an_acknowledged_dead_letter_is_kept_and_marked
        );
        $crate::delivery_conformance_case!($workbench, acknowledging_again_keeps_the_first_moment);
        $crate::delivery_conformance_case!(
            $workbench,
            an_acknowledged_dead_letter_can_still_be_retried
        );
        $crate::delivery_conformance_case!($workbench, retrying_one_dead_letter_leaves_the_others);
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
        $crate::delivery_conformance_case!(
            $workbench,
            a_dead_letter_retried_while_its_message_waits_again_stays_one_delivery
        );
        $crate::delivery_conformance_case!(
            $workbench,
            dead_letters_are_found_newest_first_as_many_as_asked_for
        );
        $crate::delivery_conformance_case!(
            $workbench,
            dead_letters_are_found_by_listener_with_every_listener_counted
        );
        $crate::delivery_conformance_case!(
            $workbench,
            acknowledged_dead_letters_are_found_only_when_asked_for
        );
        $crate::delivery_conformance_case!(
            $workbench,
            dead_letters_found_count_those_too_old_to_try_again
        );
        $crate::delivery_conformance_case!(
            $workbench,
            the_dead_letters_summary_say_whether_any_and_the_newest_not_acknowledged
        );
        $crate::delivery_conformance_case!(
            $workbench,
            trying_all_again_delivers_what_the_filter_matches_oldest_first
        );
        $crate::delivery_conformance_case!(
            $workbench,
            trying_all_again_leaves_what_is_too_old_and_the_acknowledged_unless_asked_for
        );
        $crate::delivery_conformance_case!($workbench, trying_all_again_wakes_whoever_is_waiting);
    };
}
