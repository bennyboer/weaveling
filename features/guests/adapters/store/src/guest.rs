use std::collections::BTreeMap;

use email::EmailAddress;
use eventsourcing::AccountId;
use eventsourcing::Codec;
use guests_core::{
    AccessTokenDigest, GuestEvent, GuestInvitationId, GuestName, Joiner, Joining,
    OneTimeTokenDigest, ProjectLink, Purpose, ReadingCopyLink, Subject, Through,
};
use serde::{Deserialize, Serialize};
use speech::Language;
use time::OffsetDateTime;

use crate::StoredSubject;

#[derive(Serialize, Deserialize)]
enum StoredGuestEvent {
    Joined(StoredJoining),
    AccessTokenRenewed(String),
    Renamed(String),
    ShutOut,
    LetBackIn,
    ShutOutSettled,
    Forgotten {
        delete_comments: bool,
    },
    OneTimeTokenIssued(String),
    OneTimeTokenUsed(String),
    Snapshotted {
        joined: StoredJoining,
        #[serde(with = "time::serde::rfc3339")]
        joined_at: OffsetDateTime,
        #[serde(default, with = "time::serde::rfc3339::option")]
        shut_out_at: Option<OffsetDateTime>,
        #[serde(default)]
        shut_out_settled: bool,
        one_time_tokens: Vec<StoredOneTimeToken>,
    },
}

#[derive(Serialize, Deserialize)]
struct StoredOneTimeToken {
    digest: String,
    #[serde(with = "time::serde::rfc3339")]
    issued_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
struct StoredJoining {
    invitation: String,
    subject: StoredSubject,
    project: String,
    through: StoredThrough,
    who: StoredJoiner,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
}

#[derive(Serialize, Deserialize)]
enum StoredThrough {
    Purpose(String),
    Address(String),
    Account,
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

/// How a guest's events are kept: their own link and their one-time tokens only as digests.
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
            GuestEvent::ShutOut => Self::ShutOut,
            GuestEvent::LetBackIn => Self::LetBackIn,
            GuestEvent::ShutOutSettled => Self::ShutOutSettled,
            GuestEvent::Forgotten { delete_comments } => Self::Forgotten {
                delete_comments: *delete_comments,
            },
            GuestEvent::OneTimeTokenIssued(digest) => {
                Self::OneTimeTokenIssued(digest.as_str().to_owned())
            }
            GuestEvent::OneTimeTokenUsed(digest) => {
                Self::OneTimeTokenUsed(digest.as_str().to_owned())
            }
            GuestEvent::Snapshotted {
                joined,
                joined_at,
                shut_out_at,
                shut_out_settled,
                one_time_tokens,
            } => Self::Snapshotted {
                joined: StoredJoining::from(joined),
                joined_at: *joined_at,
                shut_out_at: *shut_out_at,
                shut_out_settled: *shut_out_settled,
                one_time_tokens: one_time_tokens
                    .iter()
                    .map(|(digest, issued_at)| StoredOneTimeToken {
                        digest: digest.as_str().to_owned(),
                        issued_at: *issued_at,
                    })
                    .collect(),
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
            StoredGuestEvent::ShutOut => Self::ShutOut,
            StoredGuestEvent::LetBackIn => Self::LetBackIn,
            StoredGuestEvent::ShutOutSettled => Self::ShutOutSettled,
            StoredGuestEvent::Forgotten { delete_comments } => Self::Forgotten { delete_comments },
            StoredGuestEvent::OneTimeTokenIssued(digest) => {
                Self::OneTimeTokenIssued(OneTimeTokenDigest::kept(digest))
            }
            StoredGuestEvent::OneTimeTokenUsed(digest) => {
                Self::OneTimeTokenUsed(OneTimeTokenDigest::kept(digest))
            }
            StoredGuestEvent::Snapshotted {
                joined,
                joined_at,
                shut_out_at,
                shut_out_settled,
                one_time_tokens,
            } => Self::Snapshotted {
                joined: Joining::try_from(joined)?,
                joined_at,
                shut_out_at,
                shut_out_settled,
                one_time_tokens: one_time_tokens
                    .into_iter()
                    .map(|stored| (OneTimeTokenDigest::kept(stored.digest), stored.issued_at))
                    .collect::<BTreeMap<_, _>>(),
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
            through: match &joined.through {
                Through::Purpose(purpose) => StoredThrough::Purpose(purpose.as_str().to_owned()),
                Through::Address(email) => StoredThrough::Address(email.as_str().to_owned()),
                Through::Account => StoredThrough::Account,
            },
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
            language: joined.language.map(|language| language.tag().to_owned()),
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
            through: match stored.through {
                StoredThrough::Purpose(purpose) => Through::Purpose(Purpose::kept(purpose)),
                StoredThrough::Address(email) => {
                    Through::Address(EmailAddress::new(&email).map_err(|_| ())?)
                }
                StoredThrough::Account => Through::Account,
            },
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
            language: stored
                .language
                .map(|tag| Language::told(&tag).ok_or(()))
                .transpose()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use guests_core::{AccessToken, GuestId, OneTimeToken};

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
            through: Through::Purpose(Purpose::new("Writing group").expect("a purpose is fine")),
            who,
            language: None,
        }
    }

    #[test]
    fn every_guest_event_reads_back_as_it_was_written_without_the_access_token() {
        // given: every guest event
        let once = OneTimeToken::drawn(GuestId::generate(clock::at(1_700_000_000)));
        for event in [
            GuestEvent::Joined(joining(Some("priya@example.org"))),
            GuestEvent::Joined(joining(None)),
            GuestEvent::Joined(Joining {
                through: Through::Address(
                    EmailAddress::new("priya@example.org").expect("an address is fine"),
                ),
                language: Some(Language::German),
                ..joining(Some("priya@example.org"))
            }),
            GuestEvent::Joined(joining_as(Joiner::Account(AccountId::from("account_ada")))),
            GuestEvent::Joined(Joining {
                through: Through::Account,
                ..joining_as(Joiner::Account(AccountId::from("account_marta")))
            }),
            GuestEvent::AccessTokenRenewed(AccessToken::given("priyas-access-token").digest()),
            GuestEvent::Renamed(GuestName::new("Priya R.").expect("a name is fine")),
            GuestEvent::ShutOut,
            GuestEvent::LetBackIn,
            GuestEvent::Snapshotted {
                joined: joining(None),
                joined_at: clock::at(1_700_000_600),
                shut_out_at: Some(clock::at(1_700_000_700)),
                shut_out_settled: true,
                one_time_tokens: BTreeMap::from([(once.digest(), clock::at(1_700_000_800))]),
            },
            GuestEvent::ShutOutSettled,
            GuestEvent::Forgotten {
                delete_comments: false,
            },
            GuestEvent::Forgotten {
                delete_comments: true,
            },
            GuestEvent::OneTimeTokenIssued(once.digest()),
            GuestEvent::OneTimeTokenUsed(once.digest()),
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
