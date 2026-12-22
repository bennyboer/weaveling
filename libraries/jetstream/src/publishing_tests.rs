use std::time::Duration;

use async_nats::jetstream::consumer::{PullConsumer, pull};
use async_nats::jetstream::stream::Stream;
use futures_util::StreamExt;
use messaging::{Message, Publisher, RoutingKey};
use serde_json::{Value, json};
use test_harness::NatsFixture;

use crate::{JetStream, JetStreamError};

const READER: &str = "reader";

struct Bench {
    fixture: NatsFixture,
    jetstream: JetStream,
    reader: PullConsumer,
}

async fn a_bench() -> Bench {
    let fixture = NatsFixture::setup().await;
    let jetstream = JetStream::connect(&fixture.address(), fixture.root())
        .await
        .expect("the test's NATS should be reachable");
    jetstream
        .declare()
        .await
        .expect("an empty server takes the stream");
    let reader = crate::publishing_tests::stream_of(&jetstream)
        .await
        .create_consumer(pull::Config {
            durable_name: Some(READER.to_owned()),
            ..pull::Config::default()
        })
        .await
        .expect("a reader should be creatable");

    Bench {
        fixture,
        jetstream,
        reader,
    }
}

async fn stream_of(jetstream: &JetStream) -> Stream {
    jetstream
        .context()
        .get_stream(jetstream.stream_name())
        .await
        .expect("the stream was declared")
}

fn a_message(routing: &str, payload: Value) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a plain key parses"),
        payload,
        clock::at(1_000),
    )
}

/// What the reader is handed, each as its subject, its message id and the message it carries.
async fn read(bench: &Bench, at_most: usize) -> Vec<(String, String, Message)> {
    let mut read = Vec::new();
    let mut batch = bench
        .reader
        .fetch()
        .max_messages(at_most)
        .expires(Duration::from_millis(500))
        .messages()
        .await
        .expect("fetching should succeed");
    while let Some(Ok(handed)) = batch.next().await {
        let id = handed
            .headers
            .as_ref()
            .and_then(|headers| headers.get(async_nats::header::NATS_MESSAGE_ID))
            .map(|id| id.to_string())
            .unwrap_or_default();
        let message = serde_json::from_slice(&handed.payload).expect("a message is stored whole");
        read.push((handed.subject.to_string(), id, message));
        handed.ack().await.expect("acking should succeed");
    }

    read
}

#[tokio::test]
async fn a_message_published_is_kept_whole_under_its_subject_and_id() {
    // given: the stream with a reader
    let bench = a_bench().await;
    let message = a_message("idea.captured", json!({ "idea": "idea_loom" }));

    // when: a message is published
    bench
        .jetstream
        .publisher()
        .publish(message.clone())
        .await
        .expect("publishing should succeed");

    // then: the reader is handed it whole, under its subject and its id
    assert_eq!(
        read(&bench, 10).await,
        vec![(
            format!("{}.idea.captured", bench.fixture.root()),
            message.id.to_string(),
            message
        )]
    );
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_batch_published_twice_is_kept_once_in_its_order() {
    // given: the stream with a reader, and a batch
    let bench = a_bench().await;
    let batch = vec![
        a_message("idea.captured", json!({ "at": 1 })),
        a_message("scene.created", json!({ "at": 2 })),
        a_message("idea.renamed", json!({ "at": 3 })),
    ];

    // when: the batch is published, and published again as after a crash
    for _ in 0..2 {
        bench
            .jetstream
            .publisher()
            .publish_all(batch.clone())
            .await
            .expect("publishing should succeed");
    }

    // then: each message is kept once, in the order published
    let kept: Vec<Message> = read(&bench, 10)
        .await
        .into_iter()
        .map(|(_, _, message)| message)
        .collect();
    assert_eq!(kept, batch);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn publishing_a_batch_stops_at_the_first_message_refused() {
    // given: the stream with a reader, and a batch whose second message is too large to be taken
    let bench = a_bench().await;
    let too_large = "a".repeat(2 * 1024 * 1024);
    let batch = vec![
        a_message("idea.captured", json!({ "at": 1 })),
        a_message("idea.captured", json!({ "text": too_large })),
        a_message("idea.captured", json!({ "at": 3 })),
    ];

    // when: the batch is published
    let stopped = bench
        .jetstream
        .publisher()
        .publish_all(batch.clone())
        .await
        .expect_err("the large one should be refused");

    // then: it stopped at the second
    assert_eq!(stopped.at, 1);
    // and: only the one before it is kept
    let kept: Vec<Message> = read(&bench, 10)
        .await
        .into_iter()
        .map(|(_, _, message)| message)
        .collect();
    assert_eq!(kept, vec![batch[0].clone()]);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn declaring_the_stream_again_keeps_what_it_holds() {
    // given: the stream with a reader and a message waiting
    let bench = a_bench().await;
    let message = a_message("idea.captured", json!({}));
    bench
        .jetstream
        .publisher()
        .publish(message.clone())
        .await
        .expect("publishing should succeed");

    // when: the stream is declared again, as when the server starts again
    bench
        .jetstream
        .declare()
        .await
        .expect("declaring again should succeed");

    // then: the message is still there
    assert_eq!(read(&bench, 10).await.len(), 1);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn a_message_nobody_hears_is_not_kept() {
    // given: the stream with a reader that hears only ideas
    let fixture = NatsFixture::setup().await;
    let jetstream = JetStream::connect(&fixture.address(), fixture.root())
        .await
        .expect("the test's NATS should be reachable");
    jetstream
        .declare()
        .await
        .expect("an empty server takes the stream");
    let mut stream = crate::publishing_tests::stream_of(&jetstream).await;
    stream
        .create_consumer(pull::Config {
            durable_name: Some(READER.to_owned()),
            filter_subject: format!("{}.idea.>", fixture.root()),
            ..pull::Config::default()
        })
        .await
        .expect("a reader should be creatable");

    // when: a scene's message is published
    jetstream
        .publisher()
        .publish(a_message("scene.created", json!({})))
        .await
        .expect("publishing should succeed");

    // then: the stream keeps nothing
    let info = stream.info().await.expect("the stream answers");
    assert_eq!(info.state.messages, 0);
    fixture.cleanup().await;
}

#[tokio::test]
async fn a_root_no_stream_can_be_named_after_is_refused() {
    // when: a root with a dot is asked for
    let refused = JetStream::connect("nats://127.0.0.1:1", "weaveling.served").await;

    // then: it is refused before anything is reached
    assert!(matches!(refused, Err(JetStreamError::Misnamed(root)) if root == "weaveling.served"));
}
