use std::collections::BTreeSet;

use email::EmailAddress;
use eventsourcing::{AccountId, Codec};
use guests_core::{Consent, GuestId, KnownAs, KnownProjectGuestEvent, ProjectLink};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

#[derive(Serialize, Deserialize)]
enum StoredKnownProjectGuestEvent {
    Joined {
        project: String,
        who: StoredKnownAs,
        guest: String,
    },
    ConsentGiven(StoredConsent),
    ConsentWithdrawn(StoredConsent),
    Contacted,
    Left(String),
    Forgotten,
    Snapshotted {
        project: String,
        who: StoredKnownAs,
        guests: Vec<String>,
        consents: Vec<StoredConsent>,
        #[serde(with = "time::serde::rfc3339")]
        last_contacted_at: OffsetDateTime,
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
            } => Self::Joined {
                project: project.to_string(),
                who: StoredKnownAs::from(who),
                guest: guest.to_string(),
            },
            KnownProjectGuestEvent::ConsentGiven(consent) => {
                Self::ConsentGiven(StoredConsent::from(*consent))
            }
            KnownProjectGuestEvent::ConsentWithdrawn(consent) => {
                Self::ConsentWithdrawn(StoredConsent::from(*consent))
            }
            KnownProjectGuestEvent::Contacted => Self::Contacted,
            KnownProjectGuestEvent::Left(guest) => Self::Left(guest.to_string()),
            KnownProjectGuestEvent::Forgotten => Self::Forgotten,
            KnownProjectGuestEvent::Snapshotted {
                project,
                who,
                guests,
                consents,
                last_contacted_at,
            } => Self::Snapshotted {
                project: project.to_string(),
                who: StoredKnownAs::from(who),
                guests: guests.iter().map(ToString::to_string).collect(),
                consents: consents.iter().copied().map(StoredConsent::from).collect(),
                last_contacted_at: *last_contacted_at,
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
            } => Self::Joined {
                project: ProjectLink::from(project.as_str()),
                who: KnownAs::try_from(who)?,
                guest: guest_of(&guest)?,
            },
            StoredKnownProjectGuestEvent::ConsentGiven(consent) => {
                Self::ConsentGiven(Consent::from(consent))
            }
            StoredKnownProjectGuestEvent::ConsentWithdrawn(consent) => {
                Self::ConsentWithdrawn(Consent::from(consent))
            }
            StoredKnownProjectGuestEvent::Contacted => Self::Contacted,
            StoredKnownProjectGuestEvent::Left(guest) => Self::Left(guest_of(&guest)?),
            StoredKnownProjectGuestEvent::Forgotten => Self::Forgotten,
            StoredKnownProjectGuestEvent::Snapshotted {
                project,
                who,
                guests,
                consents,
                last_contacted_at,
            } => Self::Snapshotted {
                project: ProjectLink::from(project.as_str()),
                who: KnownAs::try_from(who)?,
                guests: guests
                    .iter()
                    .map(|guest| guest_of(guest))
                    .collect::<Result<BTreeSet<_>, ()>>()?,
                consents: consents.into_iter().map(Consent::from).collect(),
                last_contacted_at,
            },
        })
    }
}

fn guest_of(stored: &str) -> Result<GuestId, ()> {
    stored.parse::<GuestId>().map_err(|_| ())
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
            StoredKnownAs::Address(email) => {
                Self::Address(EmailAddress::new(&email).map_err(|_| ())?)
            }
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
        for event in [
            KnownProjectGuestEvent::Joined {
                project: loom.clone(),
                who: priya.clone(),
                guest,
            },
            KnownProjectGuestEvent::Joined {
                project: loom.clone(),
                who: KnownAs::Account(AccountId::from("account_ada")),
                guest,
            },
            KnownProjectGuestEvent::ConsentGiven(Consent::MentionsByMail),
            KnownProjectGuestEvent::ConsentWithdrawn(Consent::MentionsByMail),
            KnownProjectGuestEvent::ConsentGiven(Consent::InviteAgain),
            KnownProjectGuestEvent::ConsentWithdrawn(Consent::InviteAgain),
            KnownProjectGuestEvent::Contacted,
            KnownProjectGuestEvent::Left(guest),
            KnownProjectGuestEvent::Forgotten,
            KnownProjectGuestEvent::Snapshotted {
                project: loom.clone(),
                who: priya.clone(),
                guests: BTreeSet::from([guest, GuestId::generate(clock::at(1_700_000_600))]),
                consents: BTreeSet::from([Consent::MentionsByMail, Consent::InviteAgain]),
                last_contacted_at: clock::at(1_700_000_600),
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
            },
        });

        // when: it is read back
        let read = (known_project_guest_codec().event)(body);

        // then: it is no event
        assert_eq!(read, None);
    }
}
