use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryBelongings, Kept};

#[derive(Serialize, Deserialize)]
struct Written {
    kind: String,
    id: String,
    owner_kind: String,
    owner: String,
}

/// Every owner known of each thing, by the kind of owner.
impl Snapshotted for InMemoryBelongings {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .kept()
            .owners
            .iter()
            .map(|((kind, id, owner_kind), owner)| Written {
                kind: kind.clone(),
                id: id.clone(),
                owner_kind: owner_kind.clone(),
                owner: owner.clone(),
            })
            .collect();
        written.sort_by(|one, other| {
            (&one.kind, &one.id, &one.owner_kind).cmp(&(&other.kind, &other.id, &other.owner_kind))
        });

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let owners: HashMap<(String, String, String), String> = written
            .into_iter()
            .map(|each| ((each.kind, each.id, each.owner_kind), each.owner))
            .collect();
        *self.kept() = Kept { owners };

        Ok(())
    }
}
