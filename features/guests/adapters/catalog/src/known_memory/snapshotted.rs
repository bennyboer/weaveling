use eventsourcing::{AccountId, Version};
use guests_core::{GuestName, KnownAs, KnownProjectGuestId, KnownProjectGuestSummary, ProjectLink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryKnownProjectGuestCatalog, Known};
use crate::written::WrittenSubject;

#[derive(Serialize, Deserialize)]
struct Written {
    id: String,
    version: u64,
    project: String,
    who: WrittenKnownAs,
    name: Option<String>,
    subjects: Vec<WrittenSubject>,
    invited_address: Option<String>,
    with_guests: bool,
    reachable: bool,
    #[serde(with = "time::serde::rfc3339")]
    last_contacted_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
enum WrittenKnownAs {
    Address(String),
    Account(String),
}

/// Every guest a project knows: by their address or account, the name they last gave,
/// the copies they joined, and whether and when they can be reached again.
impl Snapshotted for InMemoryKnownProjectGuestCatalog {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .kept
            .values()
            .map(|summary| Written {
                id: summary.id.to_string(),
                version: summary.version.count(),
                project: summary.project.as_str().to_owned(),
                who: WrittenKnownAs::from(&summary.who),
                name: summary.name.as_ref().map(|name| name.as_str().to_owned()),
                subjects: summary.subjects.iter().map(WrittenSubject::from).collect(),
                invited_address: summary
                    .invited_address
                    .as_ref()
                    .map(|email| email.as_str().to_owned()),
                with_guests: summary.with_guests,
                reachable: summary.reachable,
                last_contacted_at: summary.last_contacted_at,
            })
            .collect();
        written.sort_by(|one, other| one.id.cmp(&other.id));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut known = Known::default();
        for each in written {
            let summary = KnownProjectGuestSummary {
                id: crate::written::id::<KnownProjectGuestId>(&each.id)?,
                version: Version::of(each.version),
                project: ProjectLink::from(each.project.as_str()),
                who: each.who.read()?,
                name: each.name.map(GuestName::kept),
                subjects: each.subjects.into_iter().map(Into::into).collect(),
                invited_address: each
                    .invited_address
                    .as_deref()
                    .map(crate::written::address)
                    .transpose()?,
                with_guests: each.with_guests,
                reachable: each.reachable,
                last_contacted_at: each.last_contacted_at,
            };
            known.kept.insert(summary.id, summary);
        }
        *self.write() = known;

        Ok(())
    }
}

impl From<&KnownAs> for WrittenKnownAs {
    fn from(who: &KnownAs) -> Self {
        match who {
            KnownAs::Address(email) => Self::Address(email.as_str().to_owned()),
            KnownAs::Account(account) => Self::Account(account.as_str().to_owned()),
        }
    }
}

impl WrittenKnownAs {
    fn read(self) -> Result<KnownAs, Unreadable> {
        Ok(match self {
            Self::Address(email) => KnownAs::Address(crate::written::address(&email)?),
            Self::Account(account) => KnownAs::Account(AccountId::from(account)),
        })
    }
}
