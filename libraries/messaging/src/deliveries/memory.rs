use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use time::OffsetDateTime;

use crate::delivering::{CLAIM_FOR, Claim, Deliveries, DeliveryError, Queued};
use crate::listening::{ListenerName, Wakes, Woken};
use crate::message::Message;
use tokio::sync::broadcast;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

struct QueuedDelivery {
    id: i64,
    listener: ListenerName,
    message: Message,
    attempts: i32,
    due_at: OffsetDateTime,
    claimed_until: Option<OffsetDateTime>,
    claim: Option<Claim>,
}

#[derive(Default)]
struct Queues {
    deliveries: Vec<QueuedDelivery>,
    last_id: i64,
}

pub struct InMemoryDeliveries {
    queues: Mutex<Queues>,
    waking: broadcast::Sender<Woken>,
}

/// How many wake-ups are held for a consumer behind; past it, it is told to look for everyone.
const WAKES_HELD: usize = 1024;

struct Waking(broadcast::Receiver<Woken>);

#[async_trait]
impl Wakes for Waking {
    async fn woken(&mut self) -> Woken {
        match self.0.recv().await {
            Ok(woken) => woken,
            Err(broadcast::error::RecvError::Lagged(_)) => Woken::Everyone,
            Err(broadcast::error::RecvError::Closed) => std::future::pending().await,
        }
    }
}

impl Default for InMemoryDeliveries {
    fn default() -> Self {
        Self {
            queues: Mutex::default(),
            waking: broadcast::channel(WAKES_HELD).0,
        }
    }
}

impl InMemoryDeliveries {
    pub fn new() -> Self {
        Self::default()
    }

    fn queues(&self) -> MutexGuard<'_, Queues> {
        self.queues.lock().expect("deliveries lock poisoned")
    }
}

impl Queues {
    fn queue(&mut self, listener: ListenerName, message: Message, due_at: OffsetDateTime) {
        if self
            .deliveries
            .iter()
            .any(|queued| queued.listener == listener && queued.message.id == message.id)
        {
            return;
        }
        self.last_id += 1;

        self.deliveries.push(QueuedDelivery {
            id: self.last_id,
            listener,
            message,
            attempts: 0,
            due_at,
            claimed_until: None,
            claim: None,
        });
    }

    fn held_by(&mut self, queued: &Queued) -> Option<usize> {
        self.deliveries
            .iter()
            .position(|held| held.id == queued.id && held.claim == Some(queued.claim))
    }
}

#[async_trait]
impl Deliveries for InMemoryDeliveries {
    async fn enqueue(
        &self,
        listener: &ListenerName,
        message: &Message,
    ) -> Result<(), DeliveryError> {
        self.queues()
            .queue(listener.clone(), message.clone(), message.occurred_at);

        let _ = self.waking.send(Woken::For(listener.clone()));

        Ok(())
    }

    async fn claim_due(
        &self,
        listener: &ListenerName,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<Vec<Queued>, DeliveryError> {
        let claim = Claim::drawn();

        Ok(self
            .queues()
            .deliveries
            .iter_mut()
            .filter(|queued| &queued.listener == listener)
            .filter(|queued| queued.due_at <= now)
            .filter(|queued| queued.claimed_until.is_none_or(|until| until < now))
            .take(at_most.max(0) as usize)
            .map(|queued| {
                queued.claimed_until = Some(now + CLAIM_FOR);
                queued.claim = Some(claim);

                Queued {
                    id: queued.id,
                    claim,
                    listener: queued.listener.clone(),
                    message: queued.message.clone(),
                    attempts: queued.attempts,
                }
            })
            .collect())
    }

    async fn mark_as_handled(&self, queued: &Queued) -> Result<(), DeliveryError> {
        let mut queues = self.queues();
        if let Some(nth) = queues.held_by(queued) {
            queues.deliveries.remove(nth);
        }

        Ok(())
    }

    async fn mark_as_refused(
        &self,
        queued: &Queued,
        _why: &str,
        again_at: OffsetDateTime,
    ) -> Result<(), DeliveryError> {
        let mut queues = self.queues();
        if let Some(nth) = queues.held_by(queued) {
            let found = &mut queues.deliveries[nth];
            found.attempts += 1;
            found.due_at = again_at;
            found.claimed_until = None;
            found.claim = None;
        }

        Ok(())
    }

    async fn give_up(
        &self,
        queued: &Queued,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        let mut queues = self.queues();

        let Some(nth) = queues.held_by(queued) else {
            return Ok(());
        };
        queues.deliveries.remove(nth);
        for (listener, message) in announced {
            queues.queue(listener.clone(), message.clone(), message.occurred_at);
        }
        drop(queues);

        for listener in crate::delivering::waiting_listeners(announced) {
            let _ = self.waking.send(Woken::For(listener.clone()));
        }

        Ok(())
    }

    async fn waiting(&self) -> Result<usize, DeliveryError> {
        Ok(self.queues().deliveries.len())
    }

    async fn wakes(&self) -> Result<Box<dyn Wakes>, DeliveryError> {
        Ok(Box::new(Waking(self.waking.subscribe())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::deliveries::suite::Workbench;

    struct InMemory(InMemoryDeliveries);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryDeliveries;

        async fn setup() -> Self {
            Self(InMemoryDeliveries::new())
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
