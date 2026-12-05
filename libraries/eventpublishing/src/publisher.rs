use std::error::Error as AnyError;
use std::str::FromStr;

use clock::text;
use eventsourcing::{AggregateContext, AggregateType, Event, EventName, Recorded};
use messaging::{Message, Misshapen, RoutingKey};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use thiserror::Error;

use crate::published::{PublishedAgent, PublishedAggregate, PublishedBody, PublishedEvent};

const SEPARATOR: &str = ".";

/// What joins the words of an event's name, so the name stays one part of the key.
const WITHIN_A_NAME: &str = "-";

#[derive(Debug, Error)]
pub enum UnreadableMessage {
    #[error("this message does not carry a published event")]
    NotAPublishedEvent(#[source] Misshapen),
    #[error("this message names its aggregate by something that is not its id")]
    NotItsId(#[source] Box<dyn AnyError + Send + Sync>),
}

pub fn routing_for(kind: AggregateType, name: EventName) -> RoutingKey {
    let event = name
        .as_str()
        .to_ascii_lowercase()
        .replace('_', WITHIN_A_NAME);

    RoutingKey::parse(&format!("{}{SEPARATOR}{event}", kind.as_str()))
        .expect("an aggregate kind and an event name hold no wildcards")
}

pub fn everything_from(kind: AggregateType) -> String {
    format!("{}{SEPARATOR}#", kind.as_str())
}

pub fn message_for<E, B>(happened: &Recorded<E>, body: fn(&E) -> Option<B>) -> Option<Message>
where
    E: Event,
    B: Serialize,
{
    if happened.metadata.is_snapshot {
        return None;
    }

    let published = PublishedEvent {
        event: PublishedBody {
            version: happened.event.version().count(),
            body: body(&happened.event)?,
        },
        aggregate: PublishedAggregate::of(&happened.metadata),
        agent: PublishedAgent::of(&happened.metadata.agent),
        occurred_at: text::serialize(happened.metadata.occurred_at),
        context: happened.metadata.context.entries().clone(),
    };
    let payload = serde_json::to_value(published)
        .expect("a published event is plain data and cannot fail to serialize");

    Some(Message::opening(
        routing_for(happened.metadata.kind, happened.event.name()),
        payload,
        happened.metadata.occurred_at,
    ))
}

pub fn published_in<B: DeserializeOwned>(
    message: &Message,
) -> Result<PublishedEvent<B>, UnreadableMessage> {
    serde_json::from_value(message.payload.clone())
        .map_err(|unread| UnreadableMessage::NotAPublishedEvent(unread.into()))
}

pub fn context_in(message: &Message) -> AggregateContext {
    message
        .payload
        .get("context")
        .and_then(AggregateContext::read)
        .unwrap_or_default()
}

pub fn aggregate_in<Id>(message: &Message) -> Result<Id, UnreadableMessage>
where
    Id: FromStr,
    Id::Err: AnyError + Send + Sync + 'static,
{
    published_in::<Value>(message)?
        .aggregate
        .id
        .parse()
        .map_err(|why| UnreadableMessage::NotItsId(Box::new(why)))
}
