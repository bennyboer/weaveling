use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use serde_json::Value;
use time::OffsetDateTime;

use crate::delivering::{
    CLAIM_FOR, Claim, DeadLetter, DeadLetterFilter, DeadLettersFound, DeadLettersSummary,
    Deliveries, DeliveryError, Queued,
};
use crate::listening::{ListenerName, Wakes, Woken};
use crate::message::Message;
use tokio::sync::broadcast;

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
    dead_letters: Vec<DeadLetter>,
    last_id: i64,
    last_dead_letter: i64,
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
        why: &str,
        at: OffsetDateTime,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        let mut queues = self.queues();

        let Some(nth) = queues.held_by(queued) else {
            return Ok(());
        };
        for (listener, message) in announced {
            queues.queue(listener.clone(), message.clone(), message.occurred_at);
        }
        let gone = queues.deliveries.remove(nth);
        queues.last_dead_letter += 1;
        let id = queues.last_dead_letter;

        queues.dead_letters.push(DeadLetter {
            id,
            listener: gone.listener,
            message: gone.message,
            attempts: gone.attempts + 1,
            why: why.to_owned(),
            given_up_at: at,
            acknowledged_at: None,
        });
        drop(queues);

        for listener in crate::delivering::waiting_listeners(announced) {
            let _ = self.waking.send(Woken::For(listener.clone()));
        }

        Ok(())
    }

    async fn dead_letters(&self) -> Result<Vec<DeadLetter>, DeliveryError> {
        Ok(self.queues().dead_letters.clone())
    }

    async fn dead_letters_found(
        &self,
        filter: &DeadLetterFilter,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<DeadLettersFound, DeliveryError> {
        let queues = self.queues();
        let shown = |dead: &&DeadLetter| filter.acknowledged_too || dead.acknowledged_at.is_none();

        let mut counted = BTreeMap::<ListenerName, i64>::new();
        for dead in queues.dead_letters.iter().filter(shown) {
            *counted.entry(dead.listener.clone()).or_default() += 1;
        }
        let mut listeners: Vec<(ListenerName, i64)> = counted.into_iter().collect();
        listeners.sort_by_key(|(_, refused)| Reverse(*refused));

        let matching: Vec<&DeadLetter> = queues
            .dead_letters
            .iter()
            .filter(|dead| filter.matches(dead))
            .collect();

        Ok(DeadLettersFound {
            matching: matching.len() as i64,
            too_old: matching
                .iter()
                .filter(|dead| !dead.may_be_tried_again(now))
                .count() as i64,
            letters: matching
                .into_iter()
                .rev()
                .take(at_most.max(0) as usize)
                .cloned()
                .collect(),
            listeners,
        })
    }

    async fn dead_letters_summary(&self) -> Result<DeadLettersSummary, DeliveryError> {
        let queues = self.queues();

        Ok(DeadLettersSummary {
            any: !queues.dead_letters.is_empty(),
            newest_not_acknowledged: queues
                .dead_letters
                .iter()
                .filter(|dead| dead.acknowledged_at.is_none())
                .map(|dead| dead.id)
                .max(),
        })
    }

    async fn retry_all(
        &self,
        filter: &DeadLetterFilter,
        at: OffsetDateTime,
    ) -> Result<(), DeliveryError> {
        let mut queues = self.queues();

        let (revived, kept): (Vec<DeadLetter>, Vec<DeadLetter>) =
            std::mem::take(&mut queues.dead_letters)
                .into_iter()
                .partition(|dead| filter.matches(dead) && dead.may_be_tried_again(at));
        queues.dead_letters = kept;
        for revived in revived {
            queues.queue(revived.listener, revived.message, at);
        }
        drop(queues);

        let _ = self.waking.send(Woken::Everyone);

        Ok(())
    }

    async fn retry(&self, dead_letter: i64, at: OffsetDateTime) -> Result<(), DeliveryError> {
        let mut queues = self.queues();

        let Some(nth) = queues
            .dead_letters
            .iter()
            .position(|dead| dead.id == dead_letter)
        else {
            return Ok(());
        };
        let revived = queues.dead_letters.remove(nth);
        queues.queue(revived.listener, revived.message, at);
        drop(queues);

        let _ = self.waking.send(Woken::Everyone);

        Ok(())
    }

    async fn acknowledge(&self, dead_letter: i64, at: OffsetDateTime) -> Result<(), DeliveryError> {
        if let Some(found) = self
            .queues()
            .dead_letters
            .iter_mut()
            .find(|dead| dead.id == dead_letter)
        {
            found.acknowledged_at.get_or_insert(at);
        }

        Ok(())
    }

    async fn forget_old_dead_letters(
        &self,
        before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, DeliveryError> {
        let at_most = at_most.max(0) as u64;
        let mut queues = self.queues();
        let mut deleted = 0;
        queues.dead_letters.retain(|dead| {
            let gone = dead.message.occurred_at < before
                && dead.acknowledged_at.is_some()
                && deleted < at_most;
            if gone {
                deleted += 1;
            }

            !gone
        });
        let mut blanked = 0;
        for dead in queues.dead_letters.iter_mut().filter(|dead| {
            dead.message.occurred_at < before
                && dead.acknowledged_at.is_none()
                && !dead.message.payload.is_null()
        }) {
            if blanked >= at_most {
                break;
            }
            dead.message.payload = Value::Null;
            blanked += 1;
        }

        Ok(deleted + blanked)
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
