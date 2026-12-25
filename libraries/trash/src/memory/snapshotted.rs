use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryTrash, Kept};

#[derive(Serialize, Deserialize)]
struct Written {
    kind: String,
    id: String,
    #[serde(with = "time::serde::rfc3339")]
    until: OffsetDateTime,
}

/// Everything in the trash, with until when it is kept there.
impl Snapshotted for InMemoryTrash {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .kept()
            .iter()
            .map(|((kind, id), until)| Written {
                kind: kind.clone(),
                id: id.clone(),
                until: *until,
            })
            .collect();
        written.sort_by(|one, other| (&one.kind, &one.id).cmp(&(&other.kind, &other.id)));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let kept: Kept = written
            .into_iter()
            .map(|each| ((each.kind, each.id), each.until))
            .collect();
        *self.kept() = kept;

        Ok(())
    }
}
