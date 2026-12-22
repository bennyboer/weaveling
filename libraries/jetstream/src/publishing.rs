use async_nats::jetstream::Context;
use async_nats::jetstream::context::PublishAckFuture;
use async_nats::jetstream::message::PublishMessage;
use async_trait::async_trait;
use messaging::{Message, Publisher, StoppedAt, Undelivered};

/// Hands messages over to the stream, each under its message id, so one handed over twice is stored once.
pub struct JetStreamPublisher {
    context: Context,
    /// The first part of every subject, `weaveling` in `weaveling.idea.captured`, and the name of the stream.
    root: String,
}

impl JetStreamPublisher {
    pub(crate) fn new(context: Context, root: String) -> Self {
        Self { context, root }
    }

    async fn send(&self, message: &Message) -> Result<PublishAckFuture, Undelivered> {
        let body = serde_json::to_vec(message).map_err(|why| undelivered(message, why))?;

        self.context
            .send_publish(
                crate::subjects::of(&self.root, &message.routing),
                PublishMessage::build()
                    .message_id(message.id.to_string())
                    .payload(body.into()),
            )
            .await
            .map_err(|why| undelivered(message, why))
    }
}

fn undelivered(
    message: &Message,
    why: impl std::error::Error + Send + Sync + 'static,
) -> Undelivered {
    Undelivered {
        routing: message.routing.clone(),
        because: Box::new(why),
    }
}

#[async_trait]
impl Publisher for JetStreamPublisher {
    async fn publish(&self, message: Message) -> Result<(), Undelivered> {
        self.publish_all(vec![message])
            .await
            .map_err(|stopped| stopped.why)
    }

    /// Sends the whole batch without waiting, then waits for the stream to take each, in order.
    /// So a batch costs about one round trip. It stops at the first message refused.
    async fn publish_all(&self, messages: Vec<Message>) -> Result<(), StoppedAt> {
        let mut sent = Vec::with_capacity(messages.len());
        let mut unsent = None;
        for (at, message) in messages.iter().enumerate() {
            match self.send(message).await {
                Ok(taking) => sent.push(taking),
                Err(why) => {
                    unsent = Some(StoppedAt { at, why });
                    break;
                }
            }
        }
        for (at, taking) in sent.into_iter().enumerate() {
            taking.await.map_err(|why| StoppedAt {
                at,
                why: undelivered(&messages[at], why),
            })?;
        }

        match unsent {
            Some(stopped) => Err(stopped),
            None => Ok(()),
        }
    }
}
