mod guest;
mod known_project_guest;

use email::{AddressDigest, EmailAddress};
use eventsourcing::{AccountId, Codec, Version};
use guests_core::{
    ForgetToken, GuestId, GuestInvitationEvent, InvitedKnownGuest, Issuing, KnownProjectGuestId,
    LinkToken, Meant, PasswordDigest, ProjectLink, Purpose, ReadingCopyLink, SharedAs, Subject,
};
use serde::{Deserialize, Serialize};
use speech::Language;
use time::OffsetDateTime;

#[derive(Serialize, Deserialize)]
enum StoredGuestInvitationEvent {
    Issued(StoredIssuing),
    GuestJoined(String),
    Withdrawn,
    Deleted,
    SharedAgain(StoredIssuing),
    InvitingAgainPrevented {
        project: String,
        by: String,
    },
    Snapshotted {
        issued: StoredIssuing,
        #[serde(with = "time::serde::rfc3339")]
        issued_at: OffsetDateTime,
        #[serde(default)]
        joined: u32,
        #[serde(default, with = "time::serde::rfc3339::option")]
        withdrawn_at: Option<OffsetDateTime>,
        #[serde(default, with = "time::serde::rfc3339::option")]
        deleted_at: Option<OffsetDateTime>,
    },
}

#[derive(Serialize, Deserialize)]
struct StoredIssuing {
    subject: StoredSubject,
    project: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    issued_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    issuer_membership_version: Option<u64>,
    meant: StoredMeant,
    token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    forget_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    password: Option<String>,
    shared_as: StoredSharedAs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    known: Option<StoredInvitedKnownGuest>,
}

#[derive(Serialize, Deserialize)]
struct StoredInvitedKnownGuest {
    known: String,
    address_told: bool,
}

#[derive(Serialize, Deserialize)]
struct StoredSharedAs {
    name: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    open_until: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
enum StoredMeant {
    Anyone {
        purpose: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u32>,
    },
    Address(String),
    Account(String),
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredSubject {
    ReadingCopy(String),
}

impl From<&Subject> for StoredSubject {
    fn from(subject: &Subject) -> Self {
        match subject {
            Subject::ReadingCopy(copy) => Self::ReadingCopy(copy.to_string()),
        }
    }
}

impl From<StoredSubject> for Subject {
    fn from(stored: StoredSubject) -> Self {
        match stored {
            StoredSubject::ReadingCopy(copy) => {
                Self::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
            }
        }
    }
}

pub use guest::guest_codec;
pub use known_project_guest::known_project_guest_codec;

pub fn codec() -> Codec<GuestInvitationEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredGuestInvitationEvent::from(event))
                .expect("a stored invitation event is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredGuestInvitationEvent>(body)
                .ok()
                .and_then(|stored| GuestInvitationEvent::try_from(stored).ok())
        },
    }
}

impl From<&GuestInvitationEvent> for StoredGuestInvitationEvent {
    fn from(event: &GuestInvitationEvent) -> Self {
        match event {
            GuestInvitationEvent::Issued(issued) => Self::Issued(StoredIssuing::from(issued)),
            GuestInvitationEvent::GuestJoined(guest) => Self::GuestJoined(guest.to_string()),
            GuestInvitationEvent::Withdrawn => Self::Withdrawn,
            GuestInvitationEvent::Deleted => Self::Deleted,
            GuestInvitationEvent::SharedAgain(issued) => {
                Self::SharedAgain(StoredIssuing::from(issued))
            }
            GuestInvitationEvent::InvitingAgainPrevented { project, by } => {
                Self::InvitingAgainPrevented {
                    project: project.to_string(),
                    by: by.as_str().to_owned(),
                }
            }
            GuestInvitationEvent::Snapshotted {
                issued,
                issued_at,
                joined,
                withdrawn_at,
                deleted_at,
            } => Self::Snapshotted {
                issued: StoredIssuing::from(issued),
                issued_at: *issued_at,
                joined: *joined,
                withdrawn_at: *withdrawn_at,
                deleted_at: *deleted_at,
            },
        }
    }
}

/// An event read back; one naming no guest that could be is no event.
impl TryFrom<StoredGuestInvitationEvent> for GuestInvitationEvent {
    type Error = ();

    fn try_from(stored: StoredGuestInvitationEvent) -> Result<Self, ()> {
        Ok(match stored {
            StoredGuestInvitationEvent::Issued(issued) => Self::Issued(Issuing::try_from(issued)?),
            StoredGuestInvitationEvent::GuestJoined(guest) => {
                Self::GuestJoined(guest.parse::<GuestId>().map_err(|_| ())?)
            }
            StoredGuestInvitationEvent::Withdrawn => Self::Withdrawn,
            StoredGuestInvitationEvent::Deleted => Self::Deleted,
            StoredGuestInvitationEvent::SharedAgain(issued) => {
                Self::SharedAgain(Issuing::try_from(issued)?)
            }
            StoredGuestInvitationEvent::InvitingAgainPrevented { project, by } => {
                Self::InvitingAgainPrevented {
                    project: ProjectLink::from(project.as_str()),
                    by: AddressDigest::kept(by),
                }
            }
            StoredGuestInvitationEvent::Snapshotted {
                issued,
                issued_at,
                joined,
                withdrawn_at,
                deleted_at,
            } => Self::Snapshotted {
                issued: Issuing::try_from(issued)?,
                issued_at,
                joined,
                withdrawn_at,
                deleted_at,
            },
        })
    }
}

impl From<&Issuing> for StoredIssuing {
    fn from(issued: &Issuing) -> Self {
        Self {
            subject: match &issued.subject {
                Subject::ReadingCopy(copy) => StoredSubject::ReadingCopy(copy.to_string()),
            },
            project: issued.project.to_string(),
            issued_by: issued.issued_by.as_ref().map(ToString::to_string),
            issuer_membership_version: issued
                .issuer_membership_version
                .map(|version| version.count()),
            meant: match &issued.meant {
                Meant::ForAnyone { purpose, at_most } => StoredMeant::Anyone {
                    purpose: purpose.as_str().to_owned(),
                    at_most: *at_most,
                },
                Meant::ForAddress(email) => StoredMeant::Address(email.as_str().to_owned()),
                Meant::ForAccount(account) => StoredMeant::Account(account.to_string()),
            },
            token: issued.token.as_str().to_owned(),
            forget_token: issued.forget_token.as_ref().map(ForgetToken::written),
            password: issued
                .password
                .as_ref()
                .map(|digest| digest.as_str().to_owned()),
            shared_as: StoredSharedAs {
                name: issued.shared_as.name.clone(),
                open_until: issued.shared_as.open_until,
            },
            language: issued.language.map(|language| language.tag().to_owned()),
            known: issued
                .known
                .as_ref()
                .map(|invited| StoredInvitedKnownGuest {
                    known: invited.known.to_string(),
                    address_told: invited.address_told,
                }),
        }
    }
}

/// An invitation issued, read back; one meant for an address that is none, is none.
impl TryFrom<StoredIssuing> for Issuing {
    type Error = ();

    fn try_from(stored: StoredIssuing) -> Result<Self, ()> {
        let meant = match stored.meant {
            StoredMeant::Anyone { purpose, at_most } => Meant::ForAnyone {
                purpose: Purpose::kept(purpose),
                at_most,
            },
            StoredMeant::Address(email) => {
                Meant::ForAddress(EmailAddress::new(&email).map_err(|_| ())?)
            }
            StoredMeant::Account(account) => Meant::ForAccount(AccountId::from(account.as_str())),
        };

        Ok(Self {
            subject: match stored.subject {
                StoredSubject::ReadingCopy(copy) => {
                    Subject::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                }
            },
            project: ProjectLink::from(stored.project.as_str()),
            issued_by: stored.issued_by.map(AccountId::from),
            issuer_membership_version: stored.issuer_membership_version.map(Version::of),
            meant,
            token: LinkToken::kept(stored.token),
            forget_token: stored
                .forget_token
                .map(|token| ForgetToken::given(&token).ok_or(()))
                .transpose()?,
            password: stored.password.map(PasswordDigest::kept),
            shared_as: SharedAs {
                name: stored.shared_as.name,
                open_until: stored.shared_as.open_until,
            },
            language: stored
                .language
                .map(|tag| Language::told(&tag).ok_or(()))
                .transpose()?,
            known: stored
                .known
                .map(|invited| {
                    Ok::<_, ()>(InvitedKnownGuest {
                        known: invited
                            .known
                            .parse::<KnownProjectGuestId>()
                            .map_err(|_| ())?,
                        address_told: invited.address_told,
                    })
                })
                .transpose()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use guests_core::GuestInvitationId;

    use super::*;

    fn round_trip(event: GuestInvitationEvent) -> Option<GuestInvitationEvent> {
        let codec = codec();

        (codec.event)((codec.body)(&event))
    }

    fn issuing(password: Option<&str>) -> Issuing {
        Issuing {
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            issued_by: Some(AccountId::from("account_ada")),
            issuer_membership_version: Some(Version::of(1)),
            meant: Meant::ForAnyone {
                purpose: Purpose::new("Beta readers").expect("a purpose is fine"),
                at_most: Some(5),
            },
            token: LinkToken::kept("token".to_owned()),
            forget_token: None,
            password: password.map(|digest| PasswordDigest::kept(digest.to_owned())),
            shared_as: SharedAs {
                name: "Draft".to_owned(),
                open_until: OffsetDateTime::from_unix_timestamp(1_700_000_000).ok(),
            },
            language: None,
            known: None,
        }
    }

    #[test]
    fn every_invitation_event_reads_back_as_it_was_written() {
        // given: every invitation event
        let at =
            |seconds| OffsetDateTime::from_unix_timestamp(seconds).expect("a plausible moment");
        for event in [
            GuestInvitationEvent::Issued(issuing(Some("$argon2id$digest"))),
            GuestInvitationEvent::Issued(Issuing {
                meant: Meant::ForAnyone {
                    purpose: Purpose::new("Writing group").expect("a purpose is fine"),
                    at_most: None,
                },
                issued_by: None,
                issuer_membership_version: None,
                ..issuing(None)
            }),
            GuestInvitationEvent::Issued(Issuing {
                meant: Meant::ForAddress(
                    EmailAddress::new("lena@example.org").expect("an address is fine"),
                ),
                forget_token: Some(ForgetToken::drawn(GuestInvitationId::generate(at(
                    1_700_000_000,
                )))),
                language: Some(Language::German),
                ..issuing(Some("$argon2id$digest"))
            }),
            GuestInvitationEvent::Issued(Issuing {
                meant: Meant::ForAddress(
                    EmailAddress::new("priya@example.org").expect("an address is fine"),
                ),
                language: Some(Language::French),
                known: Some(InvitedKnownGuest {
                    known: KnownProjectGuestId::generate(at(1_700_000_050)),
                    address_told: false,
                }),
                ..issuing(None)
            }),
            GuestInvitationEvent::Issued(Issuing {
                meant: Meant::ForAccount(AccountId::from("account_marta")),
                known: Some(InvitedKnownGuest {
                    known: KnownProjectGuestId::generate(at(1_700_000_060)),
                    address_told: false,
                }),
                ..issuing(None)
            }),
            GuestInvitationEvent::GuestJoined(GuestId::generate(at(1_700_000_100))),
            GuestInvitationEvent::Withdrawn,
            GuestInvitationEvent::Deleted,
            GuestInvitationEvent::SharedAgain(issuing(None)),
            GuestInvitationEvent::InvitingAgainPrevented {
                project: ProjectLink::from("project_loom"),
                by: AddressDigest::kept("digest_lena".to_owned()),
            },
            GuestInvitationEvent::Snapshotted {
                issued: issuing(None),
                issued_at: at(1_700_000_000),
                joined: 3,
                withdrawn_at: Some(at(1_700_000_600)),
                deleted_at: Some(at(1_700_001_200)),
            },
        ] {
            // then: it reads back as it was written
            assert_eq!(round_trip(event.clone()), Some(event));
        }
    }

    #[test]
    fn what_is_no_invitation_event_reads_as_nothing() {
        // expect: nothing
        assert_eq!(
            (codec().event)(serde_json::json!({ "Forgotten": {} })),
            None
        );
    }

    #[test]
    fn an_invitation_meant_for_an_address_that_is_none_reads_as_nothing() {
        // given: an invitation issued, written for an address that is none
        let written = serde_json::json!({
            "Issued": {
                "subject": { "ReadingCopy": "copy_loom" },
                "project": "project_loom",
                "meant": { "ForAddress": "lena@" },
                "token": "token",
            }
        });

        // expect: it reads as no event
        assert_eq!((codec().event)(written), None);
    }
}
