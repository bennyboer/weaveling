use messaging::Message;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{Entries, Entry, InMemoryOutbox};

#[derive(Serialize, Deserialize)]
struct Written {
    entries: Vec<WrittenEntry>,
    last: i64,
}

#[derive(Serialize, Deserialize)]
struct WrittenEntry {
    entry: i64,
    origin: Option<(String, String)>,
    message: Message,
    published_at: Option<i64>,
}

/// The messages waiting and those kept once published.
/// A claim is not written: a relay that claimed a message before the snapshot is gone after it.
impl Snapshotted for InMemoryOutbox {
    fn held(&self) -> Value {
        let entries = self.entries();
        let written = Written {
            entries: entries
                .held
                .iter()
                .map(|entry| WrittenEntry {
                    entry: entry.entry,
                    origin: entry.origin.clone(),
                    message: entry.message.clone(),
                    published_at: entry.published_at.map(clock::in_microseconds),
                })
                .collect(),
            last: entries.last,
        };

        serde_json::to_value(written).expect("written entries are plain data")
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = serde_json::from_value(held).map_err(|error| Unreadable {
            why: error.to_string(),
        })?;
        let mut entries = Entries {
            held: Vec::with_capacity(written.entries.len()),
            last: written.last,
        };
        for each in written.entries {
            let published_at = match each.published_at {
                Some(published_at) => Some(clock::from_microseconds(published_at).ok_or_else(
                    || Unreadable {
                        why: format!("entry {} was published at no moment there is", each.entry),
                    },
                )?),
                None => None,
            };
            entries.held.push(Entry {
                entry: each.entry,
                origin: each.origin,
                message: each.message,
                claimed_until: None,
                claim: None,
                published_at,
            });
        }
        *self.entries() = entries;
        self.waiting.notify_one();

        Ok(())
    }
}
