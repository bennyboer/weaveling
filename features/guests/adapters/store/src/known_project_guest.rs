use std::collections::BTreeSet;

use email::EmailAddress;
use eventsourcing::{AccountId, Codec};
use guests_core::{
    Consent, GuestId, GuestName, KnownAs, KnownProjectGuestEvent, ProjectLink, Subject,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::StoredSubject;

#[derive(Serialize, Deserialize)]
enum StoredKnownProjectGuestEvent {
    Joined {
        project: String,
        who: StoredKnownAs,
        guest: String,
        name: Option<String>,
        subject: StoredSubject,
        invited_address: Option<String>,
    },
    ConsentGiven(StoredConsent),
    ConsentWithdrawn(StoredConsent),
    Contacted,
    Renamed(String),
    Left(String),
    Forgotten,
    Snapshotted {
        project: String,
        who: StoredKnownAs,
        guests: Vec<String>,
        name: Option<String>,
        subjects: Vec<StoredSubject>,
        invited_address: Option<String>,
        consents: Vec<StoredConsent>,
        #[serde(with = "time::serde::rfc3339")]
        last_contacted_at: OffsetDateTime,
        #[serde(with = "time::serde::rfc3339")]
        known_since: OffsetDateTime,
    },
}

#[derive(Serialize, Deserialize)]
enum StoredKnownAs {
    Address(String),
    Account(String),
}

#[derive(Serialize, Deserialize)]
enum StoredConsent {
    MentionsByMail,
    InviteAgain,
}

/// How the events of a guest a project knows are kept.
pub fn known_project_guest_codec() -> Codec<KnownProjectGuestEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredKnownProjectGuestEvent::from(event)).expect(
                "a stored known project guest event is plain data and cannot fail to serialize",
            )
        },
        event: |body| {
            serde_json::from_value::<StoredKnownProjectGuestEvent>(body)
                .ok()
                .and_then(|stored| KnownProjectGuestEvent::try_from(stored).ok())
        },
    }
}

impl From<&KnownProjectGuestEvent> for StoredKnownProjectGuestEvent {
    fn from(event: &KnownProjectGuestEvent) -> Self {
        match event {
            KnownProjectGuestEvent::Joined {
                project,
                who,
                guest,
                name,
                subject,
                invited_address,
            } => Self::Joined {
                project: project.to_string(),
                who: StoredKnownAs::from(who),
                guest: guest.to_string(),
                name: name.as_ref().map(|name| name.as_str().to_owned()),
                subject: StoredSubject::from(subject),
                invited_address: invited_address
                    .as_ref()
                    .map(|email| email.as_str().to_owned()),
            },
            KnownProjectGuestEvent::ConsentGiven(consent) => {
                Self::ConsentGiven(StoredConsent::from(*consent))
            }
            KnownProjectGuestEvent::ConsentWithdrawn(consent) => {
                Self::ConsentWithdrawn(StoredConsent::from(*consent))
            }
            KnownProjectGuestEvent::Contacted => Self::Contacted,
            KnownProjectGuestEvent::Renamed(name) => Self::Renamed(name.as_str().to_owned()),
            KnownProjectGuestEvent::Left(guest) => Self::Left(guest.to_string()),
            KnownProjectGuestEvent::Forgotten => Self::Forgotten,
            KnownProjectGuestEvent::Snapshotted {
                project,
                who,
                guests,
                name,
                subjects,
                invited_address,
                consents,
                last_contacted_at,
                known_since,
            } => Self::Snapshotted {
                project: project.to_string(),
                who: StoredKnownAs::from(who),
                guests: guests.iter().map(ToString::to_string).collect(),
                name: name.as_ref().map(|name| name.as_str().to_owned()),
                subjects: subjects.iter().map(StoredSubject::from).collect(),
                invited_address: invited_address
                    .as_ref()
                    .map(|email| email.as_str().to_owned()),
                consents: consents.iter().copied().map(StoredConsent::from).collect(),
                last_contacted_at: *last_contacted_at,
                known_since: *known_since,
            },
        }
    }
}

/// An event read back; one naming no guest or address that could be is no event.
impl TryFrom<StoredKnownProjectGuestEvent> for KnownProjectGuestEvent {
    type Error = ();

    fn try_from(stored: StoredKnownProjectGuestEvent) -> Result<Self, ()> {
        Ok(match stored {
            StoredKnownProjectGuestEvent::Joined {
                project,
                who,
                guest,
                name,
                subject,
                invited_address,
            } => Self::Joined {
                project: ProjectLink::from(project.as_str()),
                who: KnownAs::try_from(who)?,
                guest: to_guest(&guest)?,
                name: name.map(GuestName::kept),
                subject: Subject::from(subject),
                invited_address: invited_address.as_deref().map(to_address).transpose()?,
            },
            StoredKnownProjectGuestEvent::ConsentGiven(consent) => {
                Self::ConsentGiven(Consent::from(consent))
            }
            StoredKnownProjectGuestEvent::ConsentWithdrawn(consent) => {
                Self::ConsentWithdrawn(Consent::from(consent))
            }
            StoredKnownProjectGuestEvent::Contacted => Self::Contacted,
            StoredKnownProjectGuestEvent::Renamed(name) => Self::Renamed(GuestName::kept(name)),
            StoredKnownProjectGuestEvent::Left(guest) => Self::Left(to_guest(&guest)?),
            StoredKnownProjectGuestEvent::Forgotten => Self::Forgotten,
            StoredKnownProjectGuestEvent::Snapshotted {
                project,
                who,
                guests,
                name,
                subjects,
                invited_address,
                consents,
                last_contacted_at,
                known_since,
            } => Self::Snapshotted {
                project: ProjectLink::from(project.as_str()),
                who: KnownAs::try_from(who)?,
                guests: guests
                    .iter()
                    .map(|guest| to_guest(guest))
                    .collect::<Result<BTreeSet<_>, ()>>()?,
                name: name.map(GuestName::kept),
                subjects: subjects.into_iter().map(Subject::from).collect(),
                invited_address: invited_address.as_deref().map(to_address).transpose()?,
                consents: consents.into_iter().map(Consent::from).collect(),
                last_contacted_at,
                known_since,
            },
        })
    }
}

fn to_guest(stored: &str) -> Result<GuestId, ()> {
    stored.parse::<GuestId>().map_err(|_| ())
}

fn to_address(stored: &str) -> Result<EmailAddress, ()> {
    EmailAddress::new(stored).map_err(|_| ())
}

impl From<&KnownAs> for StoredKnownAs {
    fn from(who: &KnownAs) -> Self {
        match who {
            KnownAs::Address(email) => Self::Address(email.as_str().to_owned()),
            KnownAs::Account(account) => Self::Account(account.to_string()),
        }
    }
}

/// Who is known, read back; an address that could be none is no one.
impl TryFrom<StoredKnownAs> for KnownAs {
    type Error = ();

    fn try_from(stored: StoredKnownAs) -> Result<Self, ()> {
        Ok(match stored {
            StoredKnownAs::Address(email) => Self::Address(to_address(&email)?),
            StoredKnownAs::Account(account) => Self::Account(AccountId::from(account.as_str())),
        })
    }
}

impl From<Consent> for StoredConsent {
    fn from(consent: Consent) -> Self {
        match consent {
            Consent::MentionsByMail => Self::MentionsByMail,
            Consent::InviteAgain => Self::InviteAgain,
        }
    }
}

impl From<StoredConsent> for Consent {
    fn from(stored: StoredConsent) -> Self {
        match stored {
            StoredConsent::MentionsByMail => Self::MentionsByMail,
            StoredConsent::InviteAgain => Self::InviteAgain,
        }
    }
}

#[cfg(test)]
mod tests {
    use guests_core::ReadingCopyLink;

    use super::*;

    fn round_trip(event: KnownProjectGuestEvent) -> Option<KnownProjectGuestEvent> {
        let codec = known_project_guest_codec();

        (codec.event)((codec.body)(&event))
    }

    #[test]
    fn every_known_project_guest_event_reads_back_as_it_was_written() {
        // given: every event of a known project guest
        let loom = ProjectLink::from("project_loom");
        let priya = KnownAs::Address(EmailAddress::new("priya@example.org").expect("fine"));
        let guest = GuestId::generate(clock::at(1_700_000_000));
        let copy_loom = Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"));
        for event in [
            KnownProjectGuestEvent::Joined {
                project: loom.clone(),
                who: priya.clone(),
                guest,
                name: Some(GuestName::kept("Priya".to_owned())),
                subject: copy_loom.clone(),
                invited_address: Some(EmailAddress::new("priya@example.org").expect("fine")),
            },
            KnownProjectGuestEvent::Joined {
                project: loom.clone(),
                who: KnownAs::Account(AccountId::from("account_ada")),
                guest,
                name: None,
                subject: copy_loom.clone(),
                invited_address: None,
            },
            KnownProjectGuestEvent::ConsentGiven(Consent::MentionsByMail),
            KnownProjectGuestEvent::ConsentWithdrawn(Consent::MentionsByMail),
            KnownProjectGuestEvent::ConsentGiven(Consent::InviteAgain),
            KnownProjectGuestEvent::ConsentWithdrawn(Consent::InviteAgain),
            KnownProjectGuestEvent::Contacted,
            KnownProjectGuestEvent::Renamed(GuestName::kept("Priya Raman".to_owned())),
            KnownProjectGuestEvent::Left(guest),
            KnownProjectGuestEvent::Forgotten,
            KnownProjectGuestEvent::Snapshotted {
                project: loom.clone(),
                who: priya.clone(),
                guests: BTreeSet::from([guest, GuestId::generate(clock::at(1_700_000_600))]),
                name: Some(GuestName::kept("Priya".to_owned())),
                subjects: vec![
                    copy_loom.clone(),
                    Subject::ReadingCopy(ReadingCopyLink::from("copy_weft")),
                ],
                invited_address: None,
                consents: BTreeSet::from([Consent::MentionsByMail, Consent::InviteAgain]),
                last_contacted_at: clock::at(1_700_000_600),
                known_since: clock::at(1_700_000_000),
            },
        ] {
            // then: it reads back as it was written
            assert_eq!(round_trip(event.clone()), Some(event));
        }
    }

    #[test]
    fn an_event_naming_no_guest_that_could_be_is_no_event() {
        // given: a guest joined, as kept, with an id of no guest
        let body = serde_json::json!({
            "Joined": {
                "project": "project_loom",
                "who": { "Account": "account_ada" },
                "guest": "not-a-guest",
                "name": null,
                "subject": { "ReadingCopy": "copy_loom" },
                "invited_address": null,
            },
        });

        // when: it is read back
        let read = (known_project_guest_codec().event)(body);

        // then: it is no event
        assert_eq!(read, None);
    }
}
