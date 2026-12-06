use email::EmailAddress;
use eventsourcing::AccountId;
use eventsourcing::Codec;
use guests_core::{
    AccessTokenDigest, Admission, GuestEvent, GuestInvitationId, GuestName, Joiner, Joining,
    ProjectLink, Purpose, ReadingCopyLink, Subject,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::StoredSubject;

#[derive(Serialize, Deserialize)]
enum StoredGuestEvent {
    Joined(StoredJoining),
    AccessTokenRenewed(String),
    Renamed(String),
    ShutOut(StoredAdmission),
    LetBackIn(StoredAdmission),
    Snapshotted {
        joined: StoredJoining,
        #[serde(with = "time::serde::rfc3339")]
        joined_at: OffsetDateTime,
        #[serde(default, with = "time::serde::rfc3339::option")]
        shut_out_at: Option<OffsetDateTime>,
    },
}

#[derive(Serialize, Deserialize)]
struct StoredAdmission {
    subject: StoredSubject,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<String>,
}

impl From<&Admission> for StoredAdmission {
    fn from(admission: &Admission) -> Self {
        Self {
            subject: match &admission.subject {
                Subject::ReadingCopy(copy) => StoredSubject::ReadingCopy(copy.to_string()),
            },
            account: admission.account.as_ref().map(ToString::to_string),
        }
    }
}

impl From<StoredAdmission> for Admission {
    fn from(stored: StoredAdmission) -> Self {
        Self {
            subject: match stored.subject {
                StoredSubject::ReadingCopy(copy) => {
                    Subject::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                }
            },
            account: stored.account.as_deref().map(AccountId::from),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct StoredJoining {
    invitation: String,
    subject: StoredSubject,
    project: String,
    through: String,
    who: StoredJoiner,
}

#[derive(Serialize, Deserialize)]
enum StoredJoiner {
    Account(String),
    Named {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        access_token: String,
    },
}

/// How a guest's events are kept: their own link only as its digest.
pub fn guest_codec() -> Codec<GuestEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredGuestEvent::from(event))
                .expect("a stored guest event is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredGuestEvent>(body)
                .ok()
                .and_then(|stored| GuestEvent::try_from(stored).ok())
        },
    }
}

impl From<&GuestEvent> for StoredGuestEvent {
    fn from(event: &GuestEvent) -> Self {
        match event {
            GuestEvent::Joined(joined) => Self::Joined(StoredJoining::from(joined)),
            GuestEvent::AccessTokenRenewed(access_token) => {
                Self::AccessTokenRenewed(access_token.as_str().to_owned())
            }
            GuestEvent::Renamed(name) => Self::Renamed(name.as_str().to_owned()),
            GuestEvent::ShutOut(admission) => Self::ShutOut(StoredAdmission::from(admission)),
            GuestEvent::LetBackIn(admission) => Self::LetBackIn(StoredAdmission::from(admission)),
            GuestEvent::Snapshotted {
                joined,
                joined_at,
                shut_out_at,
            } => Self::Snapshotted {
                joined: StoredJoining::from(joined),
                joined_at: *joined_at,
                shut_out_at: *shut_out_at,
            },
        }
    }
}

/// An event read back; one naming no invitation or address that could be is no event.
impl TryFrom<StoredGuestEvent> for GuestEvent {
    type Error = ();

    fn try_from(stored: StoredGuestEvent) -> Result<Self, ()> {
        Ok(match stored {
            StoredGuestEvent::Joined(joined) => Self::Joined(Joining::try_from(joined)?),
            StoredGuestEvent::AccessTokenRenewed(access_token) => {
                Self::AccessTokenRenewed(AccessTokenDigest::kept(access_token))
            }
            StoredGuestEvent::Renamed(name) => Self::Renamed(GuestName::kept(name)),
            StoredGuestEvent::ShutOut(admission) => Self::ShutOut(Admission::from(admission)),
            StoredGuestEvent::LetBackIn(admission) => Self::LetBackIn(Admission::from(admission)),
            StoredGuestEvent::Snapshotted {
                joined,
                joined_at,
                shut_out_at,
            } => Self::Snapshotted {
                joined: Joining::try_from(joined)?,
                joined_at,
                shut_out_at,
            },
        })
    }
}

impl From<&Joining> for StoredJoining {
    fn from(joined: &Joining) -> Self {
        Self {
            invitation: joined.invitation.to_string(),
            subject: match &joined.subject {
                Subject::ReadingCopy(copy) => StoredSubject::ReadingCopy(copy.to_string()),
            },
            project: joined.project.to_string(),
            through: joined.through.as_str().to_owned(),
            who: match &joined.who {
                Joiner::Account(account) => StoredJoiner::Account(account.to_string()),
                Joiner::Named {
                    name,
                    email,
                    access_token,
                } => StoredJoiner::Named {
                    name: name.as_str().to_owned(),
                    email: email.as_ref().map(ToString::to_string),
                    access_token: access_token.as_str().to_owned(),
                },
            },
        }
    }
}

impl TryFrom<StoredJoining> for Joining {
    type Error = ();

    fn try_from(stored: StoredJoining) -> Result<Self, ()> {
        Ok(Self {
            invitation: stored
                .invitation
                .parse::<GuestInvitationId>()
                .map_err(|_| ())?,
            subject: match stored.subject {
                StoredSubject::ReadingCopy(copy) => {
                    Subject::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                }
            },
            project: ProjectLink::from(stored.project.as_str()),
            through: Purpose::kept(stored.through),
            who: match stored.who {
                StoredJoiner::Account(account) => {
                    Joiner::Account(AccountId::from(account.as_str()))
                }
                StoredJoiner::Named {
                    name,
                    email,
                    access_token,
                } => Joiner::Named {
                    name: GuestName::kept(name),
                    email: email
                        .as_deref()
                        .map(EmailAddress::new)
                        .transpose()
                        .map_err(|_| ())?,
                    access_token: AccessTokenDigest::kept(access_token),
                },
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use guests_core::AccessToken;

    use super::*;

    fn round_trip(event: GuestEvent) -> Option<GuestEvent> {
        let codec = guest_codec();

        (codec.event)((codec.body)(&event))
    }

    fn joining(email: Option<&str>) -> Joining {
        joining_as(Joiner::Named {
            name: GuestName::new("Priya").expect("a name is fine"),
            email: email.map(|given| EmailAddress::new(given).expect("an address is fine")),
            access_token: AccessToken::given("priyas-access-token").digest(),
        })
    }

    fn joining_as(who: Joiner) -> Joining {
        Joining {
            invitation: GuestInvitationId::generate(clock::at(1_700_000_000)),
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            through: Purpose::new("Writing group").expect("a purpose is fine"),
            who,
        }
    }

    #[test]
    fn every_guest_event_reads_back_as_it_was_written_without_the_access_token() {
        // given: every guest event
        for event in [
            GuestEvent::Joined(joining(Some("priya@example.org"))),
            GuestEvent::Joined(joining(None)),
            GuestEvent::Joined(joining_as(Joiner::Account(AccountId::from("account_ada")))),
            GuestEvent::AccessTokenRenewed(AccessToken::given("priyas-access-token").digest()),
            GuestEvent::Renamed(GuestName::new("Priya R.").expect("a name is fine")),
            GuestEvent::ShutOut(Admission {
                subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                account: None,
            }),
            GuestEvent::LetBackIn(Admission {
                subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                account: Some(AccountId::from("account_marta")),
            }),
            GuestEvent::Snapshotted {
                joined: joining(None),
                joined_at: clock::at(1_700_000_600),
                shut_out_at: Some(clock::at(1_700_000_700)),
            },
        ] {
            // then: it reads back as it was written
            assert_eq!(round_trip(event.clone()), Some(event.clone()));
            // and: keeps the own link only as its digest
            assert!(
                !(guest_codec().body)(&event)
                    .to_string()
                    .contains("priyas-access-token")
            );
        }
    }
}
