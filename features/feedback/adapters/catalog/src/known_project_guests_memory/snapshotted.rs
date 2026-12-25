use eventsourcing::GuestId;
use feedback_core::KnownProjectGuestLink;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryKnownProjectGuests, Kept, KeptGuest};

#[derive(Serialize, Deserialize)]
struct Written {
    consents: Vec<WrittenConsent>,
    guests: Vec<WrittenGuest>,
}

#[derive(Serialize, Deserialize)]
struct WrittenConsent {
    known: String,
    consents: bool,
    #[serde(with = "time::serde::rfc3339")]
    known_since: OffsetDateTime,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenGuest {
    guest: String,
    known: String,
    #[serde(with = "time::serde::rfc3339")]
    known_since: OffsetDateTime,
    version: u64,
    let_go: bool,
}

/// Whether each guest a project knows consents to be told of mentions by mail,
/// and whom each guest is known as, since when, at which version, and whether they were let go of.
/// The tombstones of those forgotten are written with the feature's tombstones.
impl Snapshotted for InMemoryKnownProjectGuests {
    fn held(&self) -> Value {
        let kept = self.read();
        let mut consents: Vec<WrittenConsent> = kept
            .consents
            .iter()
            .map(|(known, (consents, known_since, version))| WrittenConsent {
                known: known.to_string(),
                consents: *consents,
                known_since: *known_since,
                version: *version,
            })
            .collect();
        consents.sort_by(|one, other| one.known.cmp(&other.known));
        let mut guests: Vec<WrittenGuest> = kept
            .guests
            .iter()
            .map(|(guest, held)| WrittenGuest {
                guest: guest.as_str().to_owned(),
                known: held.known.to_string(),
                known_since: held.known_since,
                version: held.version,
                let_go: held.let_go,
            })
            .collect();
        guests.sort_by(|one, other| one.guest.cmp(&other.guest));

        snapshots::written(&Written { consents, guests })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let kept = Kept {
            consents: written
                .consents
                .into_iter()
                .map(|each| {
                    (
                        KnownProjectGuestLink::from(each.known),
                        (each.consents, each.known_since, each.version),
                    )
                })
                .collect(),
            guests: written
                .guests
                .into_iter()
                .map(|each| {
                    (
                        GuestId::from(each.guest),
                        KeptGuest {
                            known: KnownProjectGuestLink::from(each.known),
                            known_since: each.known_since,
                            version: each.version,
                            let_go: each.let_go,
                        },
                    )
                })
                .collect(),
        };
        *self.write() = kept;

        Ok(())
    }
}
