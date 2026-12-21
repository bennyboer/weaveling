use thiserror::Error;
use time::OffsetDateTime;

use crate::listening::ListenerName;
use crate::message::Message;
use crate::routing::RoutingKey;

/// The first part of the routing key of a message asking one listener to be handed another again.
pub const REDELIVER: &str = "redeliver";

#[derive(Debug, Error)]
pub enum Unredeliverable {
    #[error("a redelivery names no listener: {0}")]
    Unnamed(String),
    #[error("a redelivery carries no message: {0}")]
    Uncarried(#[from] serde_json::Error),
}

impl Message {
    /// A message asking that only `listener` be handed `refused` again, on `redeliver.<listener>`.
    /// It answers the message refused, so it belongs to the same conversation.
    pub fn redelivering(listener: &ListenerName, refused: &Message, now: OffsetDateTime) -> Self {
        refused.answering(
            RoutingKey::parse(&format!("{REDELIVER}.{listener}"))
                .expect("a listener's name is a plain part of a routing key"),
            serde_json::to_value(refused).expect("a message is plain data"),
            now,
        )
    }

    /// The listener a redelivery is for and the message it carries, or nothing if this is no redelivery.
    pub fn redelivered(&self) -> Option<Result<(ListenerName, Message), Unredeliverable>> {
        match self.routing.parts() {
            [first, listener] if first == REDELIVER => Some(self.unpacked(listener)),
            _ => None,
        }
    }

    fn unpacked(&self, listener: &str) -> Result<(ListenerName, Message), Unredeliverable> {
        let listener = ListenerName::parse(listener)
            .map_err(|why| Unredeliverable::Unnamed(why.to_string()))?;

        Ok((listener, serde_json::from_value(self.payload.clone())?))
    }
}
