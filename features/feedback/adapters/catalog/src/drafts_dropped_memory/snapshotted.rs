use feedback_core::ReadingCopyLink;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{Dropped, InMemoryDraftsDropped};

#[derive(Serialize, Deserialize)]
struct Written {
    copy: String,
    #[serde(with = "time::serde::rfc3339")]
    closed_at: OffsetDateTime,
}

/// Each closed reading copy whose drafts were dropped, with the moment it closed at then.
/// The openings of the copies are written by the store that keeps them.
impl Snapshotted for InMemoryDraftsDropped {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|(copy, closed_at)| Written {
                copy: copy.to_string(),
                closed_at: *closed_at,
            })
            .collect();
        written.sort_by(|one, other| one.copy.cmp(&other.copy));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let dropped: Dropped = written
            .into_iter()
            .map(|each| (ReadingCopyLink::from(each.copy), each.closed_at))
            .collect();
        *self.write() = dropped;

        Ok(())
    }
}
