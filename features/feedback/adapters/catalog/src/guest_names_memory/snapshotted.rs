use eventsourcing::GuestId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{GuestNames, InMemoryKnownGuests};

#[derive(Serialize, Deserialize)]
struct Written {
    guest: String,
    name: String,
    version: u64,
}

/// The name each guest goes by, with the version of the guest it was told at.
/// The tombstones of guests forgotten are written with the feature's tombstones.
impl Snapshotted for InMemoryKnownGuests {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .kept
            .iter()
            .map(|(guest, (name, version))| Written {
                guest: guest.as_str().to_owned(),
                name: name.clone(),
                version: *version,
            })
            .collect();
        written.sort_by(|one, other| one.guest.cmp(&other.guest));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let names = GuestNames {
            kept: written
                .into_iter()
                .map(|each| (GuestId::from(each.guest), (each.name, each.version)))
                .collect(),
        };
        *self.write() = names;

        Ok(())
    }
}
