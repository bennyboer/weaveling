use eventsourcing::{AccountId, Version};
use guests_core::{
    GuestInvitationId, GuestInvitationSummary, InvitedKnownGuest, KnownProjectGuestId, LinkToken,
    Meant, ProjectLink, Purpose,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryGuestInvitationCatalog, Invitations};
use crate::written::WrittenSubject;

#[derive(Serialize, Deserialize)]
struct Written {
    id: String,
    version: u64,
    subject: WrittenSubject,
    project: String,
    issued_by: Option<String>,
    issuer_membership_version: Option<u64>,
    meant: WrittenMeant,
    token: String,
    joined: u32,
    asks_password: bool,
    #[serde(with = "time::serde::rfc3339")]
    issued_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    withdrawn_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    deleted_at: Option<OffsetDateTime>,
    known: Option<WrittenKnownGuest>,
}

#[derive(Serialize, Deserialize)]
enum WrittenMeant {
    Anyone {
        purpose: String,
        at_most: Option<u32>,
    },
    Address(String),
    Account(String),
}

#[derive(Serialize, Deserialize)]
struct WrittenKnownGuest {
    known: String,
    address_told: bool,
}

/// Every invitation to a subject: whom it is meant for, the token its link ends with,
/// how many joined through it, and when it was withdrawn or deleted.
impl Snapshotted for InMemoryGuestInvitationCatalog {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .kept()
            .listed
            .values()
            .map(|summary| Written {
                id: summary.id.to_string(),
                version: summary.version.count(),
                subject: WrittenSubject::from(&summary.subject),
                project: summary.project.as_str().to_owned(),
                issued_by: summary
                    .issued_by
                    .as_ref()
                    .map(|account| account.as_str().to_owned()),
                issuer_membership_version: summary.issuer_membership_version.map(Version::count),
                meant: WrittenMeant::from(&summary.meant),
                token: summary.token.as_str().to_owned(),
                joined: summary.joined,
                asks_password: summary.asks_password,
                issued_at: summary.issued_at,
                withdrawn_at: summary.withdrawn_at,
                deleted_at: summary.deleted_at,
                known: summary.known.as_ref().map(|known| WrittenKnownGuest {
                    known: known.known.to_string(),
                    address_told: known.address_told,
                }),
            })
            .collect();
        written.sort_by(|one, other| one.id.cmp(&other.id));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut invitations = Invitations::default();
        for each in written {
            let known = match each.known {
                Some(known) => Some(InvitedKnownGuest {
                    known: crate::written::id::<KnownProjectGuestId>(&known.known)?,
                    address_told: known.address_told,
                }),
                None => None,
            };
            let summary = GuestInvitationSummary {
                id: crate::written::id::<GuestInvitationId>(&each.id)?,
                version: Version::of(each.version),
                subject: each.subject.into(),
                project: ProjectLink::from(each.project.as_str()),
                issued_by: each.issued_by.map(AccountId::from),
                issuer_membership_version: each.issuer_membership_version.map(Version::of),
                meant: each.meant.read()?,
                token: LinkToken::kept(each.token),
                joined: each.joined,
                asks_password: each.asks_password,
                issued_at: each.issued_at,
                withdrawn_at: each.withdrawn_at,
                deleted_at: each.deleted_at,
                known,
            };
            invitations.listed.insert(summary.id, summary);
        }
        *self.kept() = invitations;

        Ok(())
    }
}

impl From<&Meant> for WrittenMeant {
    fn from(meant: &Meant) -> Self {
        match meant {
            Meant::ForAnyone { purpose, at_most } => Self::Anyone {
                purpose: purpose.as_str().to_owned(),
                at_most: *at_most,
            },
            Meant::ForAddress(email) => Self::Address(email.as_str().to_owned()),
            Meant::ForAccount(account) => Self::Account(account.as_str().to_owned()),
        }
    }
}

impl WrittenMeant {
    fn read(self) -> Result<Meant, Unreadable> {
        Ok(match self {
            Self::Anyone { purpose, at_most } => Meant::ForAnyone {
                purpose: Purpose::kept(purpose),
                at_most,
            },
            Self::Address(email) => Meant::ForAddress(crate::written::address(&email)?),
            Self::Account(account) => Meant::ForAccount(AccountId::from(account)),
        })
    }
}
