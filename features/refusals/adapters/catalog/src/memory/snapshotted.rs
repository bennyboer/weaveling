use messaging::{ListenerName, Message};
use refusals_core::{Refusal, RefusalId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryRefusalCatalog, Kept};

#[derive(Serialize, Deserialize)]
struct Written {
    refusal: String,
    listener: String,
    message: Message,
    attempts: i32,
    why: String,
    #[serde(with = "time::serde::rfc3339")]
    given_up_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    acknowledged_at: Option<OffsetDateTime>,
}

/// Every refusal kept, with its listener, message, attempts, why, and when it was given up and acknowledged.
impl Snapshotted for InMemoryRefusalCatalog {
    fn held(&self) -> Value {
        let written: Vec<Written> = self
            .read()
            .refusals
            .values()
            .map(|refusal| Written {
                refusal: refusal.id.to_string(),
                listener: refusal.listener.as_str().to_owned(),
                message: refusal.message.clone(),
                attempts: refusal.attempts,
                why: refusal.why.clone(),
                given_up_at: refusal.given_up_at,
                acknowledged_at: refusal.acknowledged_at,
            })
            .collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut kept = Kept {
            rebuilt_from: self.read().rebuilt_from.clone(),
            ..Kept::default()
        };
        for each in written {
            let id: RefusalId = each.refusal.parse().map_err(|_| Unreadable {
                why: format!("{} is no refusal id", each.refusal),
            })?;
            let listener = ListenerName::parse(&each.listener).map_err(|invalid| Unreadable {
                why: format!("{} gave up on a message: {invalid}", each.listener),
            })?;
            kept.refusals.insert(
                id,
                Refusal {
                    id,
                    listener,
                    message: each.message,
                    attempts: each.attempts,
                    why: each.why,
                    given_up_at: each.given_up_at,
                    acknowledged_at: each.acknowledged_at,
                },
            );
        }
        *self.write() = kept;

        Ok(())
    }
}
