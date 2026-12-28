use eventsourcing::{AccountId, Version};
use guests_core::{
    AccessTokenDigest, GuestId, GuestInvitationId, GuestName, GuestSummary, Joiner, ProjectLink,
    Purpose, Through,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{Guests, InMemoryGuestCatalog};
use crate::written::WrittenSubject;

#[derive(Serialize, Deserialize)]
struct Written {
    id: String,
    version: u64,
    invitation: String,
    subject: WrittenSubject,
    project: String,
    through: WrittenThrough,
    who: WrittenJoiner,
    #[serde(with = "time::serde::rfc3339")]
    joined_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    shut_out_at: Option<OffsetDateTime>,
    shut_out_settled: bool,
    #[serde(default, with = "time::serde::rfc3339::option")]
    last_active_at: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
enum WrittenThrough {
    Purpose(String),
    Address(String),
    Account,
}

#[derive(Serialize, Deserialize)]
enum WrittenJoiner {
    Account(String),
    Named {
        name: String,
        email: Option<String>,
        access_token: String,
    },
}

/// Every guest who joined: through which invitation, to what, who they are, and whether they are shut out.
impl Snapshotted for InMemoryGuestCatalog {
    fn held(&self) -> Value {
        let kept = self.kept();
        let mut written: Vec<Written> = kept
            .listed
            .values()
            .map(|summary| Written {
                id: summary.id.to_string(),
                version: summary.version.count(),
                invitation: summary.invitation.to_string(),
                subject: WrittenSubject::from(&summary.subject),
                project: summary.project.as_str().to_owned(),
                through: WrittenThrough::from(&summary.through),
                who: WrittenJoiner::from(&summary.who),
                joined_at: summary.joined_at,
                shut_out_at: summary.shut_out_at,
                shut_out_settled: summary.shut_out_settled,
                last_active_at: kept.last_active.get(&summary.id).copied(),
            })
            .collect();
        written.sort_by(|one, other| one.id.cmp(&other.id));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut guests = Guests::default();
        for each in written {
            let summary = GuestSummary {
                id: crate::written::id::<GuestId>(&each.id)?,
                version: Version::of(each.version),
                invitation: crate::written::id::<GuestInvitationId>(&each.invitation)?,
                subject: each.subject.into(),
                project: ProjectLink::from(each.project.as_str()),
                through: each.through.read()?,
                who: each.who.read()?,
                joined_at: each.joined_at,
                shut_out_at: each.shut_out_at,
                shut_out_settled: each.shut_out_settled,
            };
            guests
                .last_active
                .insert(summary.id, each.last_active_at.unwrap_or(summary.joined_at));
            guests.listed.insert(summary.id, summary);
        }
        *self.kept() = guests;

        Ok(())
    }
}

impl From<&Through> for WrittenThrough {
    fn from(through: &Through) -> Self {
        match through {
            Through::Purpose(purpose) => Self::Purpose(purpose.as_str().to_owned()),
            Through::Address(email) => Self::Address(email.as_str().to_owned()),
            Through::Account => Self::Account,
        }
    }
}

impl WrittenThrough {
    fn read(self) -> Result<Through, Unreadable> {
        Ok(match self {
            Self::Purpose(purpose) => Through::Purpose(Purpose::kept(purpose)),
            Self::Address(email) => Through::Address(crate::written::address(&email)?),
            Self::Account => Through::Account,
        })
    }
}

impl From<&Joiner> for WrittenJoiner {
    fn from(joiner: &Joiner) -> Self {
        match joiner {
            Joiner::Account(account) => Self::Account(account.as_str().to_owned()),
            Joiner::Named {
                name,
                email,
                access_token,
            } => Self::Named {
                name: name.as_str().to_owned(),
                email: email.as_ref().map(|email| email.as_str().to_owned()),
                access_token: access_token.as_str().to_owned(),
            },
        }
    }
}

impl WrittenJoiner {
    fn read(self) -> Result<Joiner, Unreadable> {
        Ok(match self {
            Self::Account(account) => Joiner::Account(AccountId::from(account)),
            Self::Named {
                name,
                email,
                access_token,
            } => Joiner::Named {
                name: GuestName::kept(name),
                email: email.as_deref().map(crate::written::address).transpose()?,
                access_token: AccessTokenDigest::kept(access_token),
            },
        })
    }
}
