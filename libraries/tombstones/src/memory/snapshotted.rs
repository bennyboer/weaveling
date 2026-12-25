use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryTombstones, Laid};

#[derive(Serialize, Deserialize)]
struct Written {
    kind: String,
    id: String,
    #[serde(with = "time::serde::rfc3339")]
    laid_at: OffsetDateTime,
}

/// Every tombstone laid, with when it was laid.
impl Snapshotted for InMemoryTombstones {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|((kind, id), laid_at)| Written {
                kind: kind.clone(),
                id: id.clone(),
                laid_at: *laid_at,
            })
            .collect();
        written.sort_by(|one, other| (&one.kind, &one.id).cmp(&(&other.kind, &other.id)));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let laid: Laid = written
            .into_iter()
            .map(|each| ((each.kind, each.id), each.laid_at))
            .collect();
        *self.write() = laid;

        Ok(())
    }
}
