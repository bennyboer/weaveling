use email::EmailAddress;
use eventsourcing::Codec;
use guests_core::{
    AccessTokenDigest, GuestEvent, GuestInvitationId, GuestName, Joining, ProjectLink, Purpose,
    ReadingCopyLink, Subject,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::StoredSubject;

#[derive(Serialize, Deserialize)]
enum StoredGuestEvent {
    Joined(StoredJoining),
    AccessTokenRenewed(String),
    Renamed(String),
    Snapshotted {
        joined: StoredJoining,
        #[serde(with = "time::serde::rfc3339")]
        joined_at: OffsetDateTime,
        access_token: String,
    },
}

#[derive(Serialize, Deserialize)]
struct StoredJoining {
    invitation: String,
    subject: StoredSubject,
    project: String,
    through: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    access_token: String,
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
            GuestEvent::Snapshotted {
                joined,
                joined_at,
                access_token,
            } => Self::Snapshotted {
                joined: StoredJoining::from(joined),
                joined_at: *joined_at,
                access_token: access_token.as_str().to_owned(),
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
            StoredGuestEvent::Snapshotted {
                joined,
                joined_at,
                access_token,
            } => Self::Snapshotted {
                joined: Joining::try_from(joined)?,
                joined_at,
                access_token: AccessTokenDigest::kept(access_token),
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
            name: joined.name.as_str().to_owned(),
            email: joined.email.as_ref().map(ToString::to_string),
            access_token: joined.access_token.as_str().to_owned(),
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
            name: GuestName::kept(stored.name),
            email: stored
                .email
                .as_deref()
                .map(EmailAddress::new)
                .transpose()
                .map_err(|_| ())?,
            access_token: AccessTokenDigest::kept(stored.access_token),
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
        Joining {
            invitation: GuestInvitationId::generate(clock::at(1_700_000_000)),
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            through: Purpose::new("Writing group").expect("a purpose is fine"),
            name: GuestName::new("Priya").expect("a name is fine"),
            email: email.map(|given| EmailAddress::new(given).expect("an address is fine")),
            access_token: AccessToken::given("priyas-access-token").digest(),
        }
    }

    #[test]
    fn every_guest_event_reads_back_as_it_was_written_without_the_access_token() {
        // given: every guest event
        for event in [
            GuestEvent::Joined(joining(Some("priya@example.org"))),
            GuestEvent::Joined(joining(None)),
            GuestEvent::AccessTokenRenewed(AccessToken::given("priyas-access-token").digest()),
            GuestEvent::Renamed(GuestName::new("Priya R.").expect("a name is fine")),
            GuestEvent::Snapshotted {
                joined: joining(None),
                joined_at: clock::at(1_700_000_600),
                access_token: AccessToken::given("priyas-access-token").digest(),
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
