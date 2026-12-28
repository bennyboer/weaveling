use std::sync::Arc;
use std::time::Duration;

use clock::SystemClock;
use messaging::{Broadcasting, Heard, Listener, Topic};

use crate::testing::Hearing;
use crate::{JetStream, JetStreamConsumer, NatsBroadcasting};

/// How long something broadcast may take to be heard.
/// A busy test machine runs many tests against one server, so this is generous.
const HEARD_WITHIN: Duration = Duration::from_secs(5);
/// How long a topic must stay quiet to count as hearing nothing.
const QUIET_FOR: Duration = Duration::from_millis(500);

async fn next(heard: &mut Heard) -> Option<Vec<u8>> {
    heard_within(heard, HEARD_WITHIN).await
}

async fn heard_within(heard: &mut Heard, within: Duration) -> Option<Vec<u8>> {
    tokio::time::timeout(within, heard.next())
        .await
        .ok()
        .flatten()
}

#[tokio::test]
async fn what_one_instance_broadcasts_reaches_every_instance_in_order() {
    // given: two instances connected to the server, each hearing one topic, and one hearing another
    let bench = crate::testing::a_bench().await;
    let other_instance = JetStream::connect(&bench.fixture.address(), bench.fixture.root())
        .await
        .expect("the test's NATS should be reachable");
    let first = NatsBroadcasting::new(&bench.jetstream);
    let second = NatsBroadcasting::new(&other_instance);
    let given = Topic::named("feedback-given");
    let mut first_heard = first.hear(given).await.expect("the topic is heard");
    let mut second_heard = second.hear(given).await.expect("the topic is heard");
    let mut other_heard = second
        .hear(Topic::named("access-changed"))
        .await
        .expect("the topic is heard");

    // when: the first instance broadcasts fifty things on the topic
    for told in 0..50u8 {
        first.broadcast(given, vec![told]);
    }

    // then: both instances hear them in order
    for (instance, heard) in [
        ("the instance that broadcast", &mut first_heard),
        ("the other instance", &mut second_heard),
    ] {
        for told in 0..50u8 {
            assert_eq!(
                next(heard).await,
                Some(vec![told]),
                "{instance} should have heard broadcast {told}"
            );
        }
    }
    // and: the other topic hears nothing
    assert_eq!(heard_within(&mut other_heard, QUIET_FOR).await, None);
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn what_is_broadcast_is_neither_kept_nor_heard_by_a_listener() {
    // given: a listener hearing everything, its durable consumer declared
    let bench = crate::testing::a_bench().await;
    let everything = Arc::new(Hearing::of("everything", &["#"]));
    let consumer = JetStreamConsumer::new(
        bench.jetstream.clone(),
        vec![everything.clone() as Arc<dyn Listener>],
        Arc::new(SystemClock),
    );
    consumer
        .declare()
        .await
        .expect("the consumers should be declarable");
    // and: an instance hearing a topic
    let broadcasting = NatsBroadcasting::new(&bench.jetstream);
    let given = Topic::named("feedback-given");
    let mut heard = broadcasting.hear(given).await.expect("the topic is heard");

    // when: something is broadcast on the topic
    broadcasting.broadcast(given, b"told".to_vec());

    // then: it is heard on the topic
    assert_eq!(next(&mut heard).await, Some(b"told".to_vec()));
    // and: the stream keeps nothing
    let kept = bench
        .jetstream
        .context()
        .get_stream(bench.jetstream.stream_name())
        .await
        .expect("the stream is declared")
        .info()
        .await
        .expect("the stream tells of itself")
        .state
        .messages;
    assert_eq!(kept, 0);
    bench.fixture.cleanup().await;
}
