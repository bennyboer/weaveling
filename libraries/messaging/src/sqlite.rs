use sqlx::FromRow;
use uuid::Uuid;

pub use crate::deliveries::sqlite::migrations;
use crate::{Conversation, Message, MessageId, RoutingKey, UnreadableMessage};

/// A message as SQLite keeps it, one column for each of its parts, its ids and payload as text.
/// The outbox and the deliveries name these columns alike, so either reads its rows through this.
#[derive(Debug, FromRow)]
pub struct MessageRow {
    message_id: String,
    conversation: String,
    caused_by: Option<String>,
    routing_key: String,
    payload: String,
    occurred_at: i64,
}

/// The id kept as text in the named column.
fn id_in(named: &str, written: &str) -> Result<MessageId, UnreadableMessage> {
    Uuid::parse_str(written)
        .map(MessageId::of)
        .map_err(|why| UnreadableMessage(format!("{named}: {why}")))
}

impl TryFrom<MessageRow> for Message {
    type Error = UnreadableMessage;

    fn try_from(row: MessageRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: id_in("message_id", &row.message_id)?,
            routing: RoutingKey::parse(&row.routing_key)
                .map_err(|why| UnreadableMessage(why.to_string()))?,
            conversation: Conversation::begun_by(id_in("conversation", &row.conversation)?),
            caused_by: row
                .caused_by
                .map(|caused| id_in("caused_by", &caused))
                .transpose()?,
            occurred_at: clock::from_microseconds(row.occurred_at)
                .ok_or_else(|| UnreadableMessage(format!("occurred_at: {}", row.occurred_at)))?,
            payload: serde_json::from_str(&row.payload)
                .map_err(|why| UnreadableMessage(format!("payload: {why}")))?,
        })
    }
}
