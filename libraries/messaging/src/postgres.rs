use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

pub use crate::deliveries::postgres::migrations;
use crate::{Conversation, Message, MessageId, RoutingKey, UnreadableMessage};

/// A message as PostgreSQL keeps it, one column for each of its parts.
/// The outbox and the deliveries name these columns alike, so either reads its rows through this.
#[derive(Debug, FromRow)]
pub struct MessageRow {
    message_id: Uuid,
    conversation: Uuid,
    caused_by: Option<Uuid>,
    routing_key: String,
    payload: Value,
    occurred_at: i64,
}

impl TryFrom<MessageRow> for Message {
    type Error = UnreadableMessage;

    fn try_from(row: MessageRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: MessageId::of(row.message_id),
            routing: RoutingKey::parse(&row.routing_key)
                .map_err(|why| UnreadableMessage(why.to_string()))?,
            conversation: Conversation::begun_by(MessageId::of(row.conversation)),
            caused_by: row.caused_by.map(MessageId::of),
            occurred_at: clock::from_microseconds(row.occurred_at)
                .ok_or_else(|| UnreadableMessage(format!("occurred_at: {}", row.occurred_at)))?,
            payload: row.payload,
        })
    }
}
