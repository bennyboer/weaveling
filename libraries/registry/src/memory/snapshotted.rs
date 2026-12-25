use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::InMemoryRegistry;

#[derive(Serialize, Deserialize)]
struct Written {
    kind: String,
    key: String,
    holder: String,
}

/// Every key claimed, by its kind, with the id that holds it.
impl Snapshotted for InMemoryRegistry {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .claimed
            .lock()
            .expect("registry lock poisoned")
            .iter()
            .map(|((kind, key), holder)| Written {
                kind: kind.clone(),
                key: key.clone(),
                holder: holder.clone(),
            })
            .collect();
        written.sort_by(|one, other| (&one.kind, &one.key).cmp(&(&other.kind, &other.key)));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let claimed: HashMap<(String, String), String> = written
            .into_iter()
            .map(|each| ((each.kind, each.key), each.holder))
            .collect();
        *self.claimed.lock().expect("registry lock poisoned") = claimed;

        Ok(())
    }
}
