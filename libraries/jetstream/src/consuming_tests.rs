use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use clock::SystemClock;
use messaging::{GIVEN_UP, Listener, ListenerName, Message};

use crate::JetStreamConsumer;
use crate::testing::{Bench, Hearing, Running};

async fn declared(consumer: &JetStreamConsumer) {
    consumer
        .declare()
        .await
        .expect("the consumers should be declarable");
}

fn started(consumer: JetStreamConsumer) -> Running {
    crate::testing::started(|stopped| consumer.run(stopped))
}

fn consuming(bench: &Bench, listeners: &[&Arc<Hearing>]) -> JetStreamConsumer {
    JetStreamConsumer::new(
        bench.jetstream.clone(),
        listeners
            .iter()
            .map(|listener| Arc::clone(listener) as Arc<dyn Listener>)
            .collect(),
        Arc::new(SystemClock),
    )
}

async fn left_in_hand(bench: &Bench, listener: &str) -> usize {
    bench
        .jetstream
        .context()
        .get_stream(bench.jetstream.stream_name())
        .await
        .expect("the stream is declared")
        .consumer_info(listener)
        .await
        .expect("the listener's consumer is declared")
        .num_ack_pending
}

#[tokio::test]
async fn each_listener_is_handed_what_it_hears_once() {
    // given: a listener of ideas and one of created scenes, consuming
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]));
    let scenes = Arc::new(Hearing::of("scenes", &["scene.created"]));
    let consumer = consuming(&bench, &[&ideas, &scenes]);
    declared(&consumer).await;
    let running = started(consumer);

    // when: an idea's and a scene's messages are published
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    crate::testing::published(&bench, crate::testing::a_message("scene.created")).await;

    // then: each listener is handed what it hears
    assert!(crate::testing::until(|| ideas.heard().len() == 1 && scenes.heard().len() == 1).await);
    assert_eq!(ideas.heard_routings(), vec!["idea.captured"]);
    assert_eq!(scenes.heard_routings(), vec!["scene.created"]);
    running.stopped().await;

    // when: they consume again
    let running = started(consuming(&bench, &[&ideas, &scenes]));
    tokio::time::sleep(Duration::from_secs(1)).await;
    running.stopped().await;

    // then: nothing is handed to them a second time
    assert_eq!(ideas.heard().len(), 1);
    assert_eq!(scenes.heard().len(), 1);
    // and: nothing is left in hand
    assert_eq!(left_in_hand(&bench, "ideas").await, 0);
    assert_eq!(left_in_hand(&bench, "scenes").await, 0);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_message_refused_is_offered_again_until_it_is_handled() {
    // given: a listener refusing twice, consuming
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]).refusing(2));
    let consumer = consuming(&bench, &[&ideas]);
    declared(&consumer).await;
    let running = started(consumer);

    // when: a message is published
    let publishing = std::time::Instant::now();
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;

    // then: it is handled once the listener takes it
    assert!(crate::testing::until(|| ideas.heard().len() == 1).await);
    assert_eq!(ideas.begun.load(Ordering::SeqCst), 3);
    // and: only after waiting 0.2 and 1 second between the attempts
    assert!(publishing.elapsed() >= Duration::from_millis(1_200));
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_listener_out_of_attempts_tells_it_gave_up_and_is_offered_it_no_more() {
    // given: a listener refusing every time, giving up after two attempts, and one hearing who gave up
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]).refusing(usize::MAX));
    let refusals = Arc::new(Hearing::of("refusals", &[GIVEN_UP]));
    let consumer = consuming(&bench, &[&ideas, &refusals]).giving_up_after(2);
    declared(&consumer).await;
    let running = started(consumer);

    // when: a message is published
    let message = crate::testing::a_message("idea.captured");
    crate::testing::published(&bench, message.clone()).await;

    // then: giving up on it is told after two attempts
    assert!(crate::testing::until(|| refusals.heard().len() == 1).await);
    let gave_up = refusals.heard()[0]
        .given_up()
        .expect("it tells who gave up");
    assert_eq!(gave_up.listener.to_string(), "ideas");
    assert_eq!(gave_up.refused, message);
    assert_eq!(gave_up.attempts, 2);
    // and: it is offered no more
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(ideas.begun.load(Ordering::SeqCst), 2);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_message_telling_of_giving_up_is_never_given_up_on() {
    // given: who hears giving up refusing twice, though attempts run out after one
    let bench = crate::testing::a_bench().await;
    let refusals = Arc::new(Hearing::of("refusals", &[GIVEN_UP]).refusing(2));
    let consumer = consuming(&bench, &[&refusals]).giving_up_after(1);
    declared(&consumer).await;
    let running = started(consumer);

    // when: a listener's giving up is published
    let refused = crate::testing::a_message("idea.captured");
    let names = ListenerName::parse("ideas").expect("a plain name is fine");
    let telling = Message::giving_up(&names, &refused, 5, "lagging", clock::at(2_000));
    crate::testing::published(&bench, telling.clone()).await;

    // then: it is tried until it is handled
    assert!(crate::testing::until(|| refusals.heard().len() == 1).await);
    assert_eq!(refusals.heard(), vec![telling]);
    assert_eq!(refusals.begun.load(Ordering::SeqCst), 3);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_redelivery_is_handed_only_to_the_listener_it_names() {
    // given: a listener hearing everything and one hearing ideas, consuming
    let bench = crate::testing::a_bench().await;
    let everything = Arc::new(Hearing::of("everything", &["#"]));
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]));
    let consumer = consuming(&bench, &[&everything, &ideas]);
    declared(&consumer).await;
    let running = started(consumer);

    // when: an idea's message is redelivered to the listener of ideas
    let refused = crate::testing::a_message("idea.captured");
    let named = ListenerName::parse("ideas").expect("a plain name is fine");
    crate::testing::published(
        &bench,
        Message::redelivering(&named, &refused, clock::at(3_000)),
    )
    .await;
    // and: a scene's message follows
    crate::testing::published(&bench, crate::testing::a_message("scene.created")).await;

    // then: the listener of ideas is handed the message it refused
    assert!(crate::testing::until(|| ideas.heard().len() == 1).await);
    assert_eq!(ideas.heard(), vec![refused]);
    // and: the one hearing everything only what came after
    assert!(crate::testing::until(|| everything.heard().len() == 1).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(everything.heard_routings(), vec!["scene.created"]);
    // and: the redelivery it passed over is not left in its hand
    assert_eq!(left_in_hand(&bench, "everything").await, 0);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_listener_held_up_holds_up_no_other() {
    // given: a listener held up and another one, both hearing ideas, consuming
    let bench = crate::testing::a_bench().await;
    let slow = Arc::new(Hearing::of("slow", &["idea.#"]).held_up());
    let quick = Arc::new(Hearing::of("quick", &["idea.#"]));
    let consumer = consuming(&bench, &[&slow, &quick]);
    declared(&consumer).await;
    let running = started(consumer);

    // when: two messages are published
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    crate::testing::published(&bench, crate::testing::a_message("idea.renamed")).await;

    // then: the other handles both while the first is held up
    assert!(crate::testing::until(|| quick.heard().len() == 2).await);
    assert!(slow.heard().is_empty());
    // and: the first handles them once let go
    slow.let_go();
    assert!(crate::testing::until(|| slow.heard().len() == 2).await);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_long_handling_is_not_offered_to_another_meanwhile() {
    // given: a listener taking longer than JetStream waits, with two pulling its messages
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]).taking(Duration::from_millis(2_500)));
    let consumer = consuming(&bench, &[&ideas])
        .acking_within(Duration::from_secs(1))
        .with_consumers_for_each_listener(2);
    declared(&consumer).await;
    let running = started(consumer);

    // when: a message is published
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;

    // then: it is handled once, as its handling told JetStream it went on
    assert!(crate::testing::until(|| ideas.heard().len() == 1).await);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(ideas.begun.load(Ordering::SeqCst), 1);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_handling_that_hangs_lets_its_message_go_to_another() {
    // given: a listener taking far longer than a message is kept in hand, with two pulling its messages
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]).taking(Duration::from_secs(5)));
    let consumer = consuming(&bench, &[&ideas])
        .acking_within(Duration::from_secs(1))
        .letting_go_after(Duration::from_millis(1_500))
        .with_consumers_for_each_listener(2);
    declared(&consumer).await;
    let running = started(consumer);

    // when: a message is published
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;

    // then: it is offered to the other while the first still handles it
    assert!(crate::testing::until(|| ideas.begun.load(Ordering::SeqCst) == 2).await);
    assert!(ideas.heard().is_empty());
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn stopping_settles_what_is_in_hand_and_pulls_nothing_more() {
    // given: a listener held up in the middle of a message
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]).held_up());
    let consumer = consuming(&bench, &[&ideas]);
    declared(&consumer).await;
    let running = started(consumer);
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    assert!(crate::testing::until(|| ideas.begun.load(Ordering::SeqCst) == 1).await);

    // when: it is told to stop, and let go
    let _ = running.stopping.send(true);
    ideas.let_go();
    tokio::time::timeout(Duration::from_secs(10), running.running)
        .await
        .expect("stopping should not take long")
        .expect("the consumer should not panic");

    // then: the message was handled
    assert_eq!(ideas.heard().len(), 1);
    assert_eq!(left_in_hand(&bench, "ideas").await, 0);
    // and: consuming again hands it over no second time
    let running = started(consuming(&bench, &[&ideas]));
    tokio::time::sleep(Duration::from_secs(1)).await;
    running.stopped().await;
    assert_eq!(ideas.begun.load(Ordering::SeqCst), 1);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn declaring_again_brings_what_a_listener_hears_up_to_date() {
    // given: a listener's consumer declared for ideas
    let bench = crate::testing::a_bench().await;
    let before = Arc::new(Hearing::of("listener", &["idea.#"]));
    declared(&consuming(&bench, &[&before])).await;

    // when: it is declared again for scenes
    let after = Arc::new(Hearing::of("listener", &["scene.#"]));
    let consumer = consuming(&bench, &[&after]);
    declared(&consumer).await;
    let running = started(consumer);
    // and: an idea's and a scene's messages are published
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    crate::testing::published(&bench, crate::testing::a_message("scene.created")).await;

    // then: it hears only the scene's
    assert!(crate::testing::until(|| after.heard().len() == 1).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(after.heard_routings(), vec!["scene.created"]);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn declaring_removes_the_consumers_no_listener_is_named_after_any_more() {
    // given: the consumers of a listener of ideas and of one of scenes, holding a message each
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]));
    let scenes = Arc::new(Hearing::of("scenes", &["scene.#"]));
    declared(&consuming(&bench, &[&ideas, &scenes])).await;
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    crate::testing::published(&bench, crate::testing::a_message("scene.created")).await;

    // when: only the listener of ideas is declared again
    declared(&consuming(&bench, &[&ideas])).await;

    // then: only its consumer is left, and the stream holds only what it still hears
    let mut stream = bench
        .jetstream
        .context()
        .get_stream(bench.jetstream.stream_name())
        .await
        .expect("the stream is declared");
    let mut names = stream.consumer_names();
    let mut left = Vec::new();
    while let Some(name) = futures_util::StreamExt::next(&mut names).await {
        left.push(name.expect("the consumers can be listed"));
    }
    assert_eq!(left, vec!["ideas"]);
    let held = stream
        .info()
        .await
        .expect("the stream tells what it holds")
        .state
        .messages;
    assert_eq!(held, 1);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn declaring_leaves_a_consumer_another_instance_still_pulls_from() {
    // given: an instance of the version before, whose listener of scenes pulls from its consumer
    let bench = crate::testing::a_bench().await;
    let scenes = Arc::new(Hearing::of("scenes", &["scene.#"]));
    let before = consuming(&bench, &[&scenes]);
    declared(&before).await;
    let running = started(before);
    tokio::time::sleep(Duration::from_millis(500)).await;

    // when: an instance of the version after declares only a listener of ideas
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]));
    declared(&consuming(&bench, &[&ideas])).await;

    // then: the consumer of scenes is left, and still hands its listener what it hears
    crate::testing::published(&bench, crate::testing::a_message("scene.created")).await;
    assert!(crate::testing::until(|| scenes.heard().len() == 1).await);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn what_waits_for_a_listener_is_handed_to_it_together() {
    // given: a listener's consumer, and five messages waiting for it
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]));
    let consumer = consuming(&bench, &[&ideas]);
    declared(&consumer).await;
    for _ in 0..5 {
        crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    }

    // when: the consumer starts
    let running = started(consumer);

    // then: the five are handed over together, and each is taken
    assert!(crate::testing::until(|| ideas.heard().len() == 5).await);
    assert_eq!(
        *ideas.handed_together.lock().expect("lock poisoned"),
        vec![5]
    );
    running.stopped().await;
    assert_eq!(left_in_hand(&bench, "ideas").await, 0);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_listener_whose_consumer_was_lost_declares_it_again_and_hears_on() {
    // given: a listener of ideas, consuming
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]));
    let consumer = consuming(&bench, &[&ideas]);
    declared(&consumer).await;
    let running = started(consumer);

    // when: the NATS server loses the stream and the consumer with it
    bench
        .jetstream
        .context()
        .delete_stream(bench.jetstream.stream_name())
        .await
        .expect("the stream can be deleted");
    // and: once the listener has declared them again, an idea's message is published
    assert!(
        declared_again(&bench, "ideas").await,
        "the listener declares the stream and its consumer again"
    );
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;

    // then: the listener hears it, without being started again
    assert!(crate::testing::until(|| ideas.heard().len() == 1).await);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

/// Whether the listener's consumer is there again on the stream, waiting a while for it.
async fn declared_again(bench: &Bench, listener: &str) -> bool {
    for _ in 0..1_000 {
        if let Ok(stream) = bench
            .jetstream
            .context()
            .get_stream(bench.jetstream.stream_name())
            .await
            && stream.consumer_info(listener).await.is_ok()
        {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    false
}
