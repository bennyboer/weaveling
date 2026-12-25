use messaging::{ListenerName, MessageId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{Heard, InMemoryInbox};

#[derive(Serialize, Deserialize)]
struct Written {
    listener: String,
    message: MessageId,
    #[serde(with = "time::serde::rfc3339")]
    heard_at: OffsetDateTime,
}

/// Which listener heard which message, and when, so a message heard again after a reload
/// is still taken in once.
impl Snapshotted for InMemoryInbox {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .heard()
            .iter()
            .map(|((listener, message), heard_at)| Written {
                listener: listener.as_str().to_owned(),
                message: *message,
                heard_at: *heard_at,
            })
            .collect();
        written.sort_by(|one, other| {
            (&one.listener, one.message).cmp(&(&other.listener, other.message))
        });

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut heard = Heard::new();
        for each in written {
            let listener = ListenerName::parse(&each.listener).map_err(|invalid| Unreadable {
                why: format!("{} heard a message: {invalid}", each.listener),
            })?;
            heard.insert((listener, each.message), each.heard_at);
        }
        *self.heard() = heard;

        Ok(())
    }
}
