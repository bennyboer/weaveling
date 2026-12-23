use std::sync::Arc;
use std::time::Duration;

use axum_test::TestServer;
use clock::SystemClock;
use messaging::{ListenerName, Message, Publisher, RoutingKey};
use serde_json::{Value, json};
use time::OffsetDateTime;
use tokio::sync::watch;

use crate::{Accounts, Adapters};

#[tokio::test(flavor = "multi_thread")]
async fn a_listener_giving_up_is_kept_among_the_refusals() {
    // given: the instance with every feature wired, its messages consumed
    let adapters = Adapters::in_memory(Accounts::Off, Arc::new(SystemClock)).await;
    let dispatcher = adapters.dispatcher.clone();
    let consumer = adapters.consuming();
    let server = TestServer::new(crate::app(adapters));
    let (stopping, stopped) = watch::channel(false);
    let running = tokio::spawn(consumer.run(stopped));

    // when: a listener tells that it gave up on a message
    let refused = Message::opening(
        RoutingKey::parse("idea.captured").expect("a plain key is fine"),
        json!({ "title": "a lighthouse" }),
        OffsetDateTime::now_utc(),
    );
    dispatcher
        .publish(Message::giving_up(
            &ListenerName::parse("catalogue-idea").expect("a plain name is fine"),
            &refused,
            5,
            "the catalog is gone",
            OffsetDateTime::now_utc(),
        ))
        .await
        .expect("handing a message over should succeed");

    // then: the refusals show it, for whom, how often and why
    let mut found = Value::Null;
    for _ in 0..50 {
        found = server.get("/api/refusals").await.json::<Value>();
        if found["matching"] == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(found["matching"], 1, "the refusals found were {found}");
    let kept = &found["refusals"][0];
    assert_eq!(kept["listener"], "catalogue-idea");
    assert_eq!(kept["routing"], "idea.captured");
    assert_eq!(kept["attempts"], 5);
    assert_eq!(kept["why"], "the catalog is gone");

    stopping.send(true).expect("the consumer still runs");
    running.await.expect("the consumer stops cleanly");
}
