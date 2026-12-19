use crate::shared::networking::working_copy::intent_queue::IntentQueue;

/// An intent that moves a card to a place.
type Move = (&'static str, u8);

type Queue = IntentQueue<Move, &'static str>;

/// A card moved twice is sent once, with its final place.
fn merged_after(intent: &Move, earlier: &Move) -> Option<Move> {
    (intent.0 == earlier.0).then_some(*intent)
}

fn intents(queue: &Queue) -> Vec<Move> {
    queue.intents().copied().collect()
}

#[test]
fn intents_are_sent_one_at_a_time_in_the_order_they_were_made() {
    // given: two intents about different cards
    let mut queue = Queue::new();
    queue.intend(("ash", 1), merged_after);
    queue.intend(("elm", 2), merged_after);

    // expect: the first is sent first
    assert_eq!(queue.next(), Some(("ash", 1)));
    // and: nothing more is sent while it is being sent
    assert_eq!(queue.next(), None);

    // when: it is answered
    queue.answered();

    // then: the second is sent next
    assert_eq!(queue.next(), Some(("elm", 2)));
}

#[test]
fn an_intent_waiting_is_merged_with_the_next_where_they_merge() {
    // given: an intent waiting
    let mut queue = Queue::new();
    queue.intend(("ash", 1), merged_after);

    // when: the same card is moved again, and then another card
    queue.intend(("ash", 3), merged_after);
    queue.intend(("elm", 2), merged_after);

    // then: the first card is sent once, with its final place, and the other after it
    assert_eq!(intents(&queue), [("ash", 3), ("elm", 2)]);
}

#[test]
fn the_intent_being_sent_is_never_merged() {
    // given: an intent being sent
    let mut queue = Queue::new();
    queue.intend(("ash", 1), merged_after);
    queue.next();

    // when: the same card is moved again
    queue.intend(("ash", 3), merged_after);

    // then: the second move waits behind the first
    assert_eq!(intents(&queue), [("ash", 1), ("ash", 3)]);
}

#[test]
fn an_intent_someone_waits_for_is_never_merged() {
    // given: an intent someone waits for
    let mut queue = Queue::new();
    queue.awaited(("ash", 1), "dialog");

    // when: the same card is moved again
    queue.intend(("ash", 3), merged_after);

    // then: both are sent
    assert_eq!(intents(&queue), [("ash", 1), ("ash", 3)]);

    // when: an intent someone waits for follows one waiting
    let mut queue = Queue::new();
    queue.intend(("elm", 1), merged_after);
    queue.awaited(("elm", 2), "dialog");

    // then: both are sent too
    assert_eq!(intents(&queue), [("elm", 1), ("elm", 2)]);
}

#[test]
fn an_answer_hands_back_whoever_waits_for_it() {
    // given: an intent someone waits for, and one nobody waits for
    let mut queue = Queue::new();
    queue.awaited(("ash", 1), "dialog");
    queue.intend(("elm", 2), merged_after);

    // when: the first is sent and answered
    queue.next();
    let first = queue.answered();

    // then: it hands back who waits for it
    assert_eq!(first, Some("dialog"));

    // when: the second is sent and answered
    queue.next();
    let second = queue.answered();

    // then: nobody waits for it
    assert_eq!(second, None);
    // and: nothing is left
    assert!(queue.is_empty());
}

#[test]
fn an_empty_queue_sends_nothing_and_takes_the_next_intent_at_once() {
    // given: an empty queue
    let mut queue = Queue::new();

    // expect: nothing is sent
    assert_eq!(queue.next(), None);

    // when: an intent is made
    queue.intend(("ash", 1), merged_after);

    // then: it is sent at once
    assert_eq!(queue.next(), Some(("ash", 1)));
}
