use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use tokio::sync::watch;

use crate::listening::{Publisher, Undelivered};
use crate::message::Message;

pub struct FakePublisher {
    heard: Mutex<Vec<Message>>,
    refusing: AtomicBool,
    taken_before_refusing: Mutex<Option<usize>>,
    holding: watch::Sender<bool>,
}

impl Default for FakePublisher {
    fn default() -> Self {
        Self {
            heard: Mutex::default(),
            refusing: AtomicBool::default(),
            taken_before_refusing: Mutex::default(),
            holding: watch::Sender::new(false),
        }
    }
}

impl FakePublisher {
    pub fn refusing(&self, refusing: bool) {
        self.refusing.store(refusing, Ordering::SeqCst);
        *self.countdown() = None;
    }

    /// Takes `taken` more messages, then refuses every one after them.
    pub fn refusing_after(&self, taken: usize) {
        *self.countdown() = Some(taken);
    }

    fn countdown(&self) -> MutexGuard<'_, Option<usize>> {
        self.taken_before_refusing
            .lock()
            .expect("the countdown is never poisoned")
    }

    /// While holding, a publish waits until it is let go, and then goes on as it would have.
    /// This acts like a broker that hangs, or a relay that dies mid-publish when the publish is dropped.
    pub fn holding(&self, holding: bool) {
        self.holding.send_replace(holding);
    }

    pub fn heard(&self) -> Vec<Message> {
        self.heard
            .lock()
            .expect("what was heard is never poisoned")
            .clone()
    }
}

#[async_trait]
impl Publisher for FakePublisher {
    async fn publish(&self, message: Message) -> Result<(), Undelivered> {
        let _ = self.holding.subscribe().wait_for(|held| !held).await;
        if self.refusing.load(Ordering::SeqCst) {
            return Err(Undelivered::because(message.routing, Refused));
        }
        if let Some(left) = self.countdown().as_mut() {
            if *left == 0 {
                return Err(Undelivered::because(message.routing, Refused));
            }
            *left -= 1;
        }
        self.heard
            .lock()
            .expect("what was heard is never poisoned")
            .push(message);

        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
#[error("the fake publisher was told to refuse")]
struct Refused;

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::OffsetDateTime;

    use super::*;
    use crate::routing::RoutingKey;

    fn a_message() -> Message {
        Message::opening(
            RoutingKey::parse("idea.captured").expect("a plain key"),
            json!({}),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn it_hears_what_is_published_until_told_to_refuse() {
        // given: a fake publisher
        let publisher = FakePublisher::default();
        let first = a_message();

        // when: a message is published, and another once it is told to refuse
        publisher
            .publish(first.clone())
            .await
            .expect("it listens by default");
        publisher.refusing(true);
        let refused = publisher.publish(a_message()).await;

        // then: the second is refused
        assert!(refused.is_err());
        // and: only the first was heard
        assert_eq!(publisher.heard(), [first]);
    }
}
