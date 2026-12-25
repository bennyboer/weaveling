use serde_json::{Value, json};
use snapshots::Snapshotted;
use transacting::{InMemoryTransactions, Transactions};

use crate::agent::{AccountId, Agent};
use crate::aggregate::{AggregateId, AggregateType};
use crate::context::AggregateContext;
use crate::event::Recorded;
use crate::memory::InMemoryEventStore;
use crate::store::EventStore;
use crate::testing::sample::{self, SAMPLE, SampleEvent, SampleKind};
use crate::testing::stored;
use crate::version::Version;

async fn appended(store: &InMemoryEventStore<SampleEvent>, events: &[Recorded<SampleEvent>]) {
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    let first = &events[0].metadata;
    store
        .append(
            &mut transaction,
            &first.aggregate,
            first.kind,
            Version::ZERO,
            events,
        )
        .await
        .expect("an empty stream takes its first events");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

async fn stream(
    store: &InMemoryEventStore<SampleEvent>,
    aggregate: &AggregateId,
) -> Vec<Recorded<SampleEvent>> {
    store
        .read_from(None, aggregate, SAMPLE, Version::ZERO)
        .await
        .expect("a store in memory always reads")
}

fn written_by(agent: Agent, mut events: Vec<Recorded<SampleEvent>>) -> Vec<Recorded<SampleEvent>> {
    for each in &mut events {
        each.metadata.agent = agent.clone();
        each.metadata.occurred_at =
            time::OffsetDateTime::UNIX_EPOCH + time::Duration::microseconds(1_798_194_600_123_456);
        each.metadata.context = AggregateContext::default().with("project", "project_7");
    }
    events
}

#[tokio::test]
async fn the_events_put_back_read_as_they_were_appended() {
    // given: a store holding two streams, one ending in a snapshot
    let store = InMemoryEventStore::<SampleEvent>::new();
    let first = AggregateId::from("sample_1");
    let second = AggregateId::from("sample_2");
    let first_events = written_by(
        Agent::Account(AccountId::from("author-7")),
        sample::recorded(
            &first,
            vec![
                SampleEvent::Created {
                    title: "Warp".to_owned(),
                    description: "and weft".to_owned(),
                    kind: SampleKind::Remarkable,
                },
                SampleEvent::TitleUpdated("Weft".to_owned()),
            ],
        ),
    );
    let second_events = written_by(
        Agent::System,
        sample::recorded(
            &second,
            vec![SampleEvent::Snapshotted {
                title: "Loom".to_owned(),
                description: String::new(),
                deleted: false,
                shelf: Some("upper".to_owned()),
            }],
        ),
    );
    appended(&store, &first_events).await;
    appended(&store, &second_events).await;

    // when: what it holds is put back into a store begun anew
    let held = store.snapshotted(stored::codec(), &[SAMPLE]).held();
    let begun_anew = InMemoryEventStore::<SampleEvent>::new();
    begun_anew
        .snapshotted(stored::codec(), &[SAMPLE])
        .put_back(held)
        .expect("the store reads back what it wrote");

    // then: each stream reads as it was appended
    assert_eq!(stream(&begun_anew, &first).await, first_events);
    assert_eq!(stream(&begun_anew, &second).await, second_events);
}

#[tokio::test]
async fn putting_back_takes_the_place_of_what_the_store_held() {
    // given: a store holding a stream
    let store = InMemoryEventStore::<SampleEvent>::new();
    let aggregate = sample::a_sample();
    appended(
        &store,
        &sample::recorded(&aggregate, vec![SampleEvent::Deleted]),
    )
    .await;

    // when: a snapshot of no events is put back
    store
        .snapshotted(stored::codec(), &[SAMPLE])
        .put_back(json!([]))
        .expect("no events read back as none");

    // then: the stream is gone
    assert!(stream(&store, &aggregate).await.is_empty());
}

#[tokio::test]
async fn a_stream_of_a_kind_the_store_does_not_keep_is_unreadable() {
    // given: a store holding a stream of the sample kind
    let store = InMemoryEventStore::<SampleEvent>::new();
    appended(
        &store,
        &sample::recorded(&sample::a_sample(), vec![SampleEvent::Deleted]),
    )
    .await;
    let held = store.snapshotted(stored::codec(), &[SAMPLE]).held();

    // when: it is put back into a store keeping only boards
    let put_back = InMemoryEventStore::<SampleEvent>::new()
        .snapshotted(stored::codec(), &[AggregateType::of("board")])
        .put_back(held);

    // then: it is refused, naming the kind
    let unreadable = put_back.expect_err("a kind the store does not keep cannot be read back");
    assert!(unreadable.why.contains("sample"), "{}", unreadable.why);
}

#[tokio::test]
async fn an_event_written_in_a_shape_nothing_can_read_is_unreadable() {
    // given: a store holding a stream, whose event body was rewritten into nonsense
    let store = InMemoryEventStore::<SampleEvent>::new();
    appended(
        &store,
        &sample::recorded(&sample::a_sample(), vec![SampleEvent::Deleted]),
    )
    .await;
    let mut held = store.snapshotted(stored::codec(), &[SAMPLE]).held();
    held[0]["body"] = json!({"Unheard": 1});

    // when: it is put back
    let put_back = InMemoryEventStore::<SampleEvent>::new()
        .snapshotted(stored::codec(), &[SAMPLE])
        .put_back(held);

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn what_a_store_holds_is_written_as_plain_json() {
    // given: an empty store
    let store = InMemoryEventStore::<SampleEvent>::new();

    // when: what it holds is taken
    let held = store.snapshotted(stored::codec(), &[SAMPLE]).held();

    // then: it is an empty list
    assert_eq!(held, Value::Array(Vec::new()));
}
