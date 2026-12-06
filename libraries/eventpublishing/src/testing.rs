use clock::text;
use eventsourcing::Agent;
use messaging::{Message, RoutingKey};
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::published::{PublishedAgent, PublishedAggregate};

/// A published event, as a test hands it to a listener.
/// `event` is its body, including its version and name.
/// It occurred `at`.
pub fn published(
    routing: &str,
    kind: &str,
    id: &str,
    version: u64,
    event: Value,
    agent: &Agent,
    at: OffsetDateTime,
) -> Message {
    published_in_context(routing, kind, id, version, event, json!({}), agent, at)
}

/// A published event with what its context tells of the aggregate, as a test hands it to a listener.
#[allow(clippy::too_many_arguments)]
pub fn published_in_context(
    routing: &str,
    kind: &str,
    id: &str,
    version: u64,
    event: Value,
    context: Value,
    agent: &Agent,
    at: OffsetDateTime,
) -> Message {
    let mut payload = json!({
        "event": event,
        "aggregate": PublishedAggregate {
            id: id.to_owned(),
            kind: kind.to_owned(),
            version,
        },
        "agent": PublishedAgent::of(agent),
        "occurred_at": text::serialize(at),
    });
    if context.as_object().is_some_and(|told| !told.is_empty()) {
        payload["context"] = context;
    }

    Message::opening(
        RoutingKey::parse(routing).expect("a published event's routing key holds no wildcards"),
        payload,
        at,
    )
}
