use serde::{Deserialize, Serialize};
use thiserror::Error;
use time::OffsetDateTime;

use crate::listening::ListenerName;
use crate::message::Message;
use crate::routing::RoutingKey;

/// The routing key of the message telling that a listener gave up on a message.
pub const GIVEN_UP: &str = "refusal.given-up";

/// What a listener that gave up tells: who it was, the message it refused, how often it tried and why it failed.
/// The moment it gave up is when the announcement happened.
#[derive(Debug, Clone, PartialEq)]
pub struct GaveUp {
    pub listener: ListenerName,
    pub refused: Message,
    pub attempts: i32,
    pub why: String,
    pub at: OffsetDateTime,
}

#[derive(Debug, Error)]
pub enum Unannounced {
    #[error("this message does not tell that a listener gave up: {0}")]
    NotGivenUp(RoutingKey),
    #[error("an announcement names no listener: {0}")]
    Unnamed(String),
    #[error("an announcement carries no refused message: {0}")]
    Uncarried(#[from] serde_json::Error),
}

/// What a message telling that a listener gave up carries as its payload.
#[derive(Serialize, Deserialize)]
struct GivingUpPayload {
    listener: String,
    refused: Message,
    attempts: i32,
    why: String,
}

impl Message {
    /// The message telling that `listener` gave up on `refused` after `attempts` tries, for `why`.
    /// It answers the message refused, so it belongs to the same conversation.
    pub fn giving_up(
        listener: &ListenerName,
        refused: &Message,
        attempts: i32,
        why: &str,
        now: OffsetDateTime,
    ) -> Self {
        let payload = GivingUpPayload {
            listener: listener.to_string(),
            refused: refused.clone(),
            attempts,
            why: why.to_owned(),
        };

        refused.answering(
            RoutingKey::parse(GIVEN_UP).expect("the routing key of giving up is plain"),
            serde_json::to_value(payload).expect("an announcement is plain data"),
            now,
        )
    }

    /// Whether this tells that a listener gave up, so a listener that gives up on it tells nobody.
    pub fn tells_of_giving_up(&self) -> bool {
        self.routing.to_string() == GIVEN_UP
    }

    /// What this message tells of a listener that gave up.
    pub fn given_up(&self) -> Result<GaveUp, Unannounced> {
        if !self.tells_of_giving_up() {
            return Err(Unannounced::NotGivenUp(self.routing.clone()));
        }
        let payload: GivingUpPayload = serde_json::from_value(self.payload.clone())?;

        Ok(GaveUp {
            listener: ListenerName::parse(&payload.listener)
                .map_err(|why| Unannounced::Unnamed(why.to_string()))?,
            refused: payload.refused,
            attempts: payload.attempts,
            why: payload.why,
            at: self.occurred_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn refused() -> Message {
        Message::opening(
            RoutingKey::parse("idea.captured").expect("a plain key is fine"),
            json!({ "title": "a lighthouse" }),
            clock::at(1_000),
        )
    }

    fn listener() -> ListenerName {
        ListenerName::parse("catalogue-idea").expect("a plain name is fine")
    }

    #[test]
    fn giving_up_tells_who_gave_up_on_what_how_often_why_and_when() {
        // given: a message a listener refused
        let refused = refused();

        // when: the listener gives up on it, and what that tells is read back
        let told = Message::giving_up(
            &listener(),
            &refused,
            5,
            "the catalog is gone",
            clock::at(1_100),
        )
        .given_up()
        .expect("an announcement made here is read back");

        // then: it tells all of it, the moment it gave up included
        assert_eq!(
            told,
            GaveUp {
                listener: listener(),
                refused,
                attempts: 5,
                why: "the catalog is gone".to_owned(),
                at: clock::at(1_100),
            }
        );
    }

    #[test]
    fn giving_up_answers_the_message_refused() {
        // given: a message a listener refused
        let refused = refused();

        // when: the listener gives up on it
        let announcement = Message::giving_up(&listener(), &refused, 5, "gone", clock::at(1_100));

        // then: it goes out on its own key, in the refused message's conversation, caused by it
        assert_eq!(announcement.routing.to_string(), GIVEN_UP);
        assert_eq!(announcement.conversation, refused.conversation);
        assert_eq!(announcement.caused_by, Some(refused.id));
        assert!(announcement.tells_of_giving_up());
        assert!(!refused.tells_of_giving_up());
    }

    #[test]
    fn a_message_of_something_else_tells_nobody_gave_up() {
        // expect: reading another message as giving up fails, naming its key
        assert!(matches!(
            refused().given_up(),
            Err(Unannounced::NotGivenUp(routing)) if routing.to_string() == "idea.captured"
        ));
    }
}
