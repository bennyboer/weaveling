use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryDeliveries, QueuedDelivery, Queues};
use crate::listening::{ListenerName, Woken};
use crate::message::Message;

#[derive(Serialize, Deserialize)]
struct Written {
    deliveries: Vec<WrittenDelivery>,
    last_id: i64,
}

#[derive(Serialize, Deserialize)]
struct WrittenDelivery {
    id: i64,
    listener: String,
    message: Message,
    attempts: i32,
    #[serde(with = "time::serde::rfc3339")]
    due_at: OffsetDateTime,
}

/// The deliveries still to be handled, each with its attempts and when it is due.
/// A claim is not written: a consumer that claimed a delivery before the snapshot is gone after it.
impl Snapshotted for InMemoryDeliveries {
    fn held(&self) -> Value {
        let queues = self.queues();
        let written = Written {
            deliveries: queues
                .deliveries
                .iter()
                .map(|queued| WrittenDelivery {
                    id: queued.id,
                    listener: queued.listener.as_str().to_owned(),
                    message: queued.message.clone(),
                    attempts: queued.attempts,
                    due_at: queued.due_at,
                })
                .collect(),
            last_id: queues.last_id,
        };

        serde_json::to_value(written).expect("written deliveries are plain data")
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = serde_json::from_value(held).map_err(|error| Unreadable {
            why: error.to_string(),
        })?;
        let mut queues = Queues {
            deliveries: Vec::with_capacity(written.deliveries.len()),
            last_id: written.last_id,
        };
        for each in written.deliveries {
            let listener = ListenerName::parse(&each.listener).map_err(|invalid| Unreadable {
                why: format!("delivery {} is for {}: {invalid}", each.id, each.listener),
            })?;
            queues.deliveries.push(QueuedDelivery {
                id: each.id,
                listener,
                message: each.message,
                attempts: each.attempts,
                due_at: each.due_at,
                claimed_until: None,
                claim: None,
            });
        }
        *self.queues() = queues;
        let _ = self.waking.send(Woken::Everyone);

        Ok(())
    }
}
