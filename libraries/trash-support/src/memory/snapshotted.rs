use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{Heard, InMemoryKnownTrash, Told};

#[derive(Serialize, Deserialize)]
struct Written {
    kind: String,
    id: String,
    in_the_trash: bool,
    version: u64,
}

/// Everything heard, whether it lies in the trash, and the version that was told at.
/// The tombstones are written by the feature's tombstones.
impl Snapshotted for InMemoryKnownTrash {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|((kind, id), told)| Written {
                kind: kind.clone(),
                id: id.clone(),
                in_the_trash: told.in_the_trash,
                version: told.version,
            })
            .collect();
        written.sort_by(|one, other| (&one.kind, &one.id).cmp(&(&other.kind, &other.id)));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let heard: Heard = written
            .into_iter()
            .map(|each| {
                (
                    (each.kind, each.id),
                    Told {
                        in_the_trash: each.in_the_trash,
                        version: each.version,
                    },
                )
            })
            .collect();
        *self.write() = heard;

        Ok(())
    }
}
