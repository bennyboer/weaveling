use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use axum_test::TestServer;
use clock::SystemClock;
use mailing::LoggingMailer;
use outbox::Cadence;
use serde_json::{Value, json};
use test_harness::NatsFixture;
use weaveling_instance::{
    Accounts, Adapters, AssetSettings, InstanceLimits, MailLimit, Relays, Secrets, Storage,
    Transport,
};

#[tokio::test(flavor = "multi_thread")]
async fn over_nats_a_captured_idea_travels_all_the_way_to_its_catalog() {
    // given: a server in memory whose messages travel on NATS
    let fixture = NatsFixture::setup().await;
    let messages = Transport::Nats {
        address: fixture.address(),
        root: fixture.root().to_owned(),
        max_bytes: jetstream::MAX_BYTES,
    }
    .connected()
    .await
    .expect("the test's NATS takes the stream");
    let adapters = Adapters::keeping_assets(
        Storage::InMemory(None),
        messages.carried(),
        Accounts::Off,
        Arc::new(LoggingMailer),
        None,
        MailLimit::default(),
        InstanceLimits::default(),
        AssetSettings::default().keeping(Accounts::Off),
        Secrets::drawn(),
        Arc::new(SystemClock),
    )
    .await
    .expect("nothing kept in memory needs preparing");
    let consuming = messages.consuming(&adapters);
    let outboxes = adapters.outboxes();
    let server = TestServer::new(weaveling_instance::app(adapters));
    // and: its listeners' consumers declared before its relays start
    let consumers = consuming
        .ready()
        .await
        .expect("the test's NATS takes the consumers");
    let relays = Relays::started(
        outboxes,
        |stopped| consumers.run(stopped),
        Cadence {
            deliver_every: Duration::from_millis(10),
            ..Cadence::default()
        },
    );
    // and: a project
    let project = server
        .post("/api/projects")
        .json(&json!({ "name": "Kept in mind" }))
        .await
        .json::<Value>()["id"]
        .as_str()
        .expect("a project is made with an id")
        .to_owned();

    // when: an idea is captured in it, once the ideas have heard it was started
    let mut captured = StatusCode::NOT_FOUND;
    for _ in 0..1_000 {
        captured = server
            .post("/api/ideas")
            .json(&json!({ "project": project, "title": "A girl in a wood" }))
            .await
            .status_code();
        if captured != StatusCode::NOT_FOUND {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(captured, StatusCode::CREATED);

    // then: it reaches the catalog of ideas
    let mut listed = Value::Null;
    for _ in 0..1_000 {
        listed = server
            .get(&format!("/api/ideas?project={project}"))
            .await
            .json::<Value>()["ideas"]
            .clone();
        if listed.as_array().is_some_and(|ideas| !ideas.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        listed[0]["title"], "A girl in a wood",
        "the catalog only hears of an idea through the stream on NATS"
    );

    relays.stop().await;
    fixture.cleanup().await;
}
