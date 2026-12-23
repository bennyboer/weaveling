use std::sync::Arc;

use async_nats::Subscriber;
use futures_util::StreamExt;
use futures_util::stream::SelectAll;
use messaging::{Delivery, Listener, Message};
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::{JetStream, JetStreamError};

/// Hands each fleeting listener what it hears over plain NATS, on this instance.
/// Every instance subscribes for itself, so each hears every message, as a live broadcast wants.
/// Nothing is kept for them. What comes while an instance does not listen,
/// or while a listener falls far behind, is lost to it. A message refused is let go by.
/// Kept listeners are left to `JetStreamConsumer`.
pub struct FleetingSubscriptions {
    subscribed: Vec<(Arc<dyn Listener>, SelectAll<Subscriber>)>,
}

impl FleetingSubscriptions {
    /// Subscribes each fleeting listener to the subjects its subscriptions hear.
    /// Once this returns, the server knows of every subscription,
    /// so what is published from then on reaches them.
    pub async fn subscribe(
        jetstream: &JetStream,
        listeners: Vec<Arc<dyn Listener>>,
    ) -> Result<Self, JetStreamError> {
        let client = jetstream.context().client();
        let mut subscribed = Vec::new();
        for listener in listeners {
            if listener.delivery() != Delivery::Fleeting {
                continue;
            }
            let mut subjects = Vec::new();
            for subscription in listener.listens_to() {
                subjects.extend(jetstream.subjects_heard_by(&subscription)?);
            }
            let mut subscribers = Vec::new();
            for subject in crate::subjects::without_overlaps(subjects) {
                subscribers.push(
                    client
                        .subscribe(subject)
                        .await
                        .map_err(JetStreamError::unreachable)?,
                );
            }
            subscribed.push((listener, futures_util::stream::select_all(subscribers)));
        }
        client.flush().await.map_err(JetStreamError::unreachable)?;

        Ok(Self { subscribed })
    }

    /// Hands each listener what it hears, one message after another, until stopped.
    /// Stopped, it takes nothing more, and lets the message in hand be handled before it returns.
    pub async fn run(self, stopped: watch::Receiver<bool>) {
        let mut running = JoinSet::new();
        for (listener, heard) in self.subscribed {
            running.spawn(crate::fleeting::hearing(listener, heard, stopped.clone()));
        }

        while running.join_next().await.is_some() {}
    }
}

async fn hearing(
    listener: Arc<dyn Listener>,
    mut heard: SelectAll<Subscriber>,
    mut stopped: watch::Receiver<bool>,
) {
    loop {
        if *stopped.borrow() {
            return;
        }
        let next = tokio::select! {
            _ = stopped.changed() => return,
            next = heard.next() => next,
        };
        let Some(next) = next else {
            return;
        };
        let message: Message = match serde_json::from_slice(&next.payload) {
            Ok(message) => message,
            Err(why) => {
                tracing::error!(listener = %listener.named(), subject = %next.subject, error = %why, "a message heard is no message, so it is let go by");

                continue;
            }
        };
        if let Err(refused) = listener.handle(&message).await {
            tracing::debug!(
                listener = %listener.named(),
                error = %messaging::down_to_the_cause(&refused),
                "a fleeting listener let a message go by"
            );
        }
    }
}
