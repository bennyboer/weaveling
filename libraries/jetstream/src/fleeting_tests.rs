use std::sync::Arc;
use std::time::Duration;

use messaging::Listener;

use crate::FleetingSubscriptions;
use crate::testing::{Bench, Hearing, Running};

async fn subscribed(bench: &Bench, listeners: &[&Arc<Hearing>]) -> Running {
    let subscriptions = FleetingSubscriptions::subscribe(
        &bench.jetstream,
        listeners
            .iter()
            .map(|listener| Arc::clone(listener) as Arc<dyn Listener>)
            .collect(),
    )
    .await
    .expect("the test's NATS takes subscriptions");

    crate::testing::started(|stopped| subscriptions.run(stopped))
}

#[tokio::test]
async fn every_instance_hears_what_is_published() {
    // given: two instances, each with its own fleeting listener of the same name
    let bench = crate::testing::a_bench().await;
    let first = Arc::new(Hearing::of("ideas-live", &["idea.#"]).fleeting());
    let second = Arc::new(Hearing::of("ideas-live", &["idea.#"]).fleeting());
    let first_running = subscribed(&bench, &[&first]).await;
    let second_running = subscribed(&bench, &[&second]).await;

    // when: an idea's and a scene's messages are published to the stream
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    crate::testing::published(&bench, crate::testing::a_message("scene.created")).await;

    // then: each instance hears the idea's
    assert!(crate::testing::until(|| first.heard().len() == 1 && second.heard().len() == 1).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(first.heard_routings(), vec!["idea.captured"]);
    assert_eq!(second.heard_routings(), vec!["idea.captured"]);
    first_running.stopped().await;
    second_running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_message_refused_is_let_go_by() {
    // given: a fleeting listener refusing once
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(
        Hearing::of("ideas-live", &["idea.#"])
            .fleeting()
            .refusing(1),
    );
    let running = subscribed(&bench, &[&ideas]).await;

    // when: two messages are published
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    crate::testing::published(&bench, crate::testing::a_message("idea.renamed")).await;

    // then: only the second is heard, the refused one never comes again
    assert!(crate::testing::until(|| ideas.heard().len() == 1).await);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(ideas.heard_routings(), vec!["idea.renamed"]);
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_kept_listener_is_left_to_its_durable_consumer() {
    // given: a kept listener among the subscriptions
    let bench = crate::testing::a_bench().await;
    let kept = Arc::new(Hearing::of("ideas", &["idea.#"]));
    let fleeting = Arc::new(Hearing::of("ideas-live", &["idea.#"]).fleeting());
    let running = subscribed(&bench, &[&kept, &fleeting]).await;

    // when: a message is published
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;

    // then: only the fleeting one hears it here
    assert!(crate::testing::until(|| fleeting.heard().len() == 1).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(kept.heard().is_empty());
    running.stopped().await;
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn stopping_lets_the_message_in_hand_be_handled_and_hears_nothing_more() {
    // given: a fleeting listener held up in the middle of a message
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas-live", &["idea.#"]).fleeting().held_up());
    let running = subscribed(&bench, &[&ideas]).await;
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    assert!(
        crate::testing::until(|| ideas.begun.load(std::sync::atomic::Ordering::SeqCst) == 1).await
    );

    // when: it is told to stop, and let go
    let _ = running.stopping.send(true);
    ideas.let_go();
    tokio::time::timeout(Duration::from_secs(10), running.running)
        .await
        .expect("stopping should not take long")
        .expect("hearing should not panic");
    // and: another message is published
    crate::testing::published(&bench, crate::testing::a_message("idea.renamed")).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    // then: only the message in hand was handled
    assert_eq!(ideas.heard_routings(), vec!["idea.captured"]);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn what_is_no_message_is_let_go_by() {
    // given: a fleeting listener of ideas
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas-live", &["idea.#"]).fleeting());
    let running = subscribed(&bench, &[&ideas]).await;

    // when: something that is no message is sent on an idea's subject
    let client = bench.jetstream.context().client();
    let subject = format!("{}.idea.captured", bench.jetstream.stream_name());
    client
        .publish(subject, "not a message".into())
        .await
        .expect("the test's NATS takes it");
    // and: a message follows
    crate::testing::published(&bench, crate::testing::a_message("idea.renamed")).await;

    // then: the message is heard
    assert!(crate::testing::until(|| ideas.heard().len() == 1).await);
    assert_eq!(ideas.heard_routings(), vec!["idea.renamed"]);
    running.stopped().await;
    bench.fixture.cleanup().await;
}
