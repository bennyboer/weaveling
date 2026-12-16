use std::collections::BTreeMap;

use accounts_core::{
    AccountEvent, AccountName, DeclineReason, DeletionAskedBy, EmailAddress, Key, KeyId, KeyName,
    KeyRole, Lock, LockKind, LockReason, PendingDeletion, PictureId, PreferredWay, SecondStepWay,
    Totp,
};
use eventsourcing::Codec;
use serde::{Deserialize, Serialize};
use speech::Language;
use time::OffsetDateTime;

#[derive(Serialize, Deserialize)]
enum StoredAccountEvent {
    SignedUp {
        email: String,
        name: String,
    },
    SignedUpByInvitation {
        email: String,
        name: String,
    },
    EmailVerified,
    PasswordReset,
    BecameOperator,
    StoppedBeingOperator,
    Locked {
        kind: StoredLockKind,
        reason: String,
    },
    Unlocked {
        kind: StoredLockKind,
    },
    InvitationDeclined {
        invitation: String,
        reason: StoredDeclineReason,
    },
    InvitationTakenUp {
        invitation: String,
    },
    TotpAdded,
    RecoveryCodesDrawn,
    RecoveryCodeUsed,
    TotpRemoved,
    KeyAdded {
        key: String,
        name: String,
        role: StoredKeyRole,
    },
    KeyRenamed {
        key: String,
        name: String,
    },
    KeyRemoved {
        key: String,
    },
    KeyDemoted {
        key: String,
    },
    PreferredWayChosen {
        way: StoredPreferredWay,
    },
    PictureChanged {
        picture: String,
        previous: Option<String>,
        drop_previous: bool,
    },
    PictureRemoved {
        picture: String,
        drop: bool,
    },
    LanguageChosen {
        language: String,
    },
    DeletionAsked {
        #[serde(with = "time::serde::rfc3339")]
        until: OffsetDateTime,
        by: StoredDeletionAskedBy,
        delete_comments: bool,
    },
    DeletionCalledOff,
    Deleted {
        delete_comments: bool,
    },
    Snapshotted {
        email: String,
        name: String,
        verified: bool,
        #[serde(with = "time::serde::rfc3339")]
        signed_up_at: OffsetDateTime,
        #[serde(default, with = "time::serde::rfc3339::option")]
        sessions_since: Option<OffsetDateTime>,
        operator: bool,
        locks: Vec<StoredLock>,
        #[serde(default)]
        totp: Option<StoredTotp>,
        #[serde(default)]
        keys: Vec<StoredKey>,
        #[serde(default)]
        recovery_codes_left: usize,
        #[serde(default)]
        preferred_way: StoredPreferredWay,
        #[serde(default)]
        picture: Option<String>,
        #[serde(default)]
        language: Option<String>,
        #[serde(default)]
        pending_deletion: Option<StoredPendingDeletion>,
        delete_comments: bool,
        #[serde(default)]
        gone: bool,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum StoredDeletionAskedBy {
    Holder,
    Operator,
}

impl From<DeletionAskedBy> for StoredDeletionAskedBy {
    fn from(by: DeletionAskedBy) -> Self {
        match by {
            DeletionAskedBy::Holder => Self::Holder,
            DeletionAskedBy::Operator => Self::Operator,
        }
    }
}

impl From<StoredDeletionAskedBy> for DeletionAskedBy {
    fn from(by: StoredDeletionAskedBy) -> Self {
        match by {
            StoredDeletionAskedBy::Holder => Self::Holder,
            StoredDeletionAskedBy::Operator => Self::Operator,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy)]
struct StoredPendingDeletion {
    #[serde(with = "time::serde::rfc3339")]
    until: OffsetDateTime,
    asked_by: StoredDeletionAskedBy,
}

impl From<PendingDeletion> for StoredPendingDeletion {
    fn from(pending: PendingDeletion) -> Self {
        Self {
            until: pending.until,
            asked_by: pending.asked_by.into(),
        }
    }
}

impl From<StoredPendingDeletion> for PendingDeletion {
    fn from(pending: StoredPendingDeletion) -> Self {
        Self {
            until: pending.until,
            asked_by: pending.asked_by.into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
#[serde(rename_all = "kebab-case")]
enum StoredPreferredWay {
    Totp,
    Key,
    #[default]
    LastUsed,
}

impl From<PreferredWay> for StoredPreferredWay {
    fn from(way: PreferredWay) -> Self {
        match way {
            PreferredWay::Chosen(SecondStepWay::Totp) => Self::Totp,
            PreferredWay::Chosen(SecondStepWay::Key) => Self::Key,
            PreferredWay::LastUsed => Self::LastUsed,
        }
    }
}

impl From<StoredPreferredWay> for PreferredWay {
    fn from(way: StoredPreferredWay) -> Self {
        match way {
            StoredPreferredWay::Totp => Self::Chosen(SecondStepWay::Totp),
            StoredPreferredWay::Key => Self::Chosen(SecondStepWay::Key),
            StoredPreferredWay::LastUsed => Self::LastUsed,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum StoredDeclineReason {
    AddressHasAccount,
    TurnedDown,
}

impl From<DeclineReason> for StoredDeclineReason {
    fn from(reason: DeclineReason) -> Self {
        match reason {
            DeclineReason::AddressHasAccount => Self::AddressHasAccount,
            DeclineReason::TurnedDown => Self::TurnedDown,
        }
    }
}

impl From<StoredDeclineReason> for DeclineReason {
    fn from(reason: StoredDeclineReason) -> Self {
        match reason {
            StoredDeclineReason::AddressHasAccount => Self::AddressHasAccount,
            StoredDeclineReason::TurnedDown => Self::TurnedDown,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum StoredLockKind {
    Operator,
}

impl From<LockKind> for StoredLockKind {
    fn from(kind: LockKind) -> Self {
        match kind {
            LockKind::Operator => Self::Operator,
        }
    }
}

impl From<StoredLockKind> for LockKind {
    fn from(kind: StoredLockKind) -> Self {
        match kind {
            StoredLockKind::Operator => Self::Operator,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct StoredLock {
    kind: StoredLockKind,
    reason: String,
    #[serde(with = "time::serde::rfc3339")]
    since: OffsetDateTime,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
struct StoredTotp {
    #[serde(with = "time::serde::rfc3339")]
    since: OffsetDateTime,
}

impl From<Totp> for StoredTotp {
    fn from(totp: Totp) -> Self {
        Self { since: totp.since }
    }
}

impl From<StoredTotp> for Totp {
    fn from(totp: StoredTotp) -> Self {
        Self { since: totp.since }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum StoredKeyRole {
    Primary,
    SecondFactor,
}

impl From<KeyRole> for StoredKeyRole {
    fn from(role: KeyRole) -> Self {
        match role {
            KeyRole::Primary => Self::Primary,
            KeyRole::SecondFactor => Self::SecondFactor,
        }
    }
}

impl From<StoredKeyRole> for KeyRole {
    fn from(role: StoredKeyRole) -> Self {
        match role {
            StoredKeyRole::Primary => Self::Primary,
            StoredKeyRole::SecondFactor => Self::SecondFactor,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct StoredKey {
    key: String,
    name: String,
    role: StoredKeyRole,
    #[serde(with = "time::serde::rfc3339")]
    since: OffsetDateTime,
}

pub fn codec() -> Codec<AccountEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredAccountEvent::from(event))
                .expect("a stored account event is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredAccountEvent>(body)
                .ok()
                .and_then(|stored| AccountEvent::try_from(stored).ok())
        },
    }
}

impl From<&AccountEvent> for StoredAccountEvent {
    fn from(event: &AccountEvent) -> Self {
        match event {
            AccountEvent::SignedUp { email, name } => Self::SignedUp {
                email: email.to_string(),
                name: name.to_string(),
            },
            AccountEvent::SignedUpByInvitation { email, name } => Self::SignedUpByInvitation {
                email: email.to_string(),
                name: name.to_string(),
            },
            AccountEvent::EmailVerified => Self::EmailVerified,
            AccountEvent::PasswordReset => Self::PasswordReset,
            AccountEvent::BecameOperator => Self::BecameOperator,
            AccountEvent::StoppedBeingOperator => Self::StoppedBeingOperator,
            AccountEvent::Locked { kind, reason } => Self::Locked {
                kind: (*kind).into(),
                reason: reason.to_string(),
            },
            AccountEvent::Unlocked { kind } => Self::Unlocked {
                kind: (*kind).into(),
            },
            AccountEvent::InvitationDeclined { invitation, reason } => Self::InvitationDeclined {
                invitation: invitation.clone(),
                reason: (*reason).into(),
            },
            AccountEvent::InvitationTakenUp { invitation } => Self::InvitationTakenUp {
                invitation: invitation.clone(),
            },
            AccountEvent::TotpAdded => Self::TotpAdded,
            AccountEvent::RecoveryCodesDrawn => Self::RecoveryCodesDrawn,
            AccountEvent::RecoveryCodeUsed => Self::RecoveryCodeUsed,
            AccountEvent::TotpRemoved => Self::TotpRemoved,
            AccountEvent::KeyAdded { key, name, role } => Self::KeyAdded {
                key: key.to_string(),
                name: name.to_string(),
                role: (*role).into(),
            },
            AccountEvent::KeyRenamed { key, name } => Self::KeyRenamed {
                key: key.to_string(),
                name: name.to_string(),
            },
            AccountEvent::KeyRemoved { key } => Self::KeyRemoved {
                key: key.to_string(),
            },
            AccountEvent::KeyDemoted { key } => Self::KeyDemoted {
                key: key.to_string(),
            },
            AccountEvent::PreferredWayChosen { way } => {
                Self::PreferredWayChosen { way: (*way).into() }
            }
            AccountEvent::PictureChanged {
                picture,
                previous,
                drop_previous,
            } => Self::PictureChanged {
                picture: picture.to_string(),
                previous: previous.as_ref().map(ToString::to_string),
                drop_previous: *drop_previous,
            },
            AccountEvent::PictureRemoved { picture, drop } => Self::PictureRemoved {
                picture: picture.to_string(),
                drop: *drop,
            },
            AccountEvent::LanguageChosen { language } => Self::LanguageChosen {
                language: language.tag().to_owned(),
            },
            AccountEvent::DeletionAsked {
                until,
                by,
                delete_comments,
            } => Self::DeletionAsked {
                until: *until,
                by: (*by).into(),
                delete_comments: *delete_comments,
            },
            AccountEvent::DeletionCalledOff => Self::DeletionCalledOff,
            AccountEvent::Deleted { delete_comments } => Self::Deleted {
                delete_comments: *delete_comments,
            },
            AccountEvent::Snapshotted {
                email,
                name,
                verified,
                signed_up_at,
                sessions_since,
                operator,
                locks,
                totp,
                keys,
                recovery_codes_left,
                preferred_way,
                picture,
                language,
                pending_deletion,
                delete_comments,
                gone,
            } => Self::Snapshotted {
                email: email.to_string(),
                name: name.to_string(),
                verified: *verified,
                signed_up_at: *signed_up_at,
                sessions_since: *sessions_since,
                operator: *operator,
                locks: locks
                    .iter()
                    .map(|(kind, lock)| StoredLock {
                        kind: (*kind).into(),
                        reason: lock.reason.to_string(),
                        since: lock.since,
                    })
                    .collect(),
                totp: totp.map(Into::into),
                keys: keys
                    .iter()
                    .map(|(key, held)| StoredKey {
                        key: key.to_string(),
                        name: held.name.to_string(),
                        role: held.role.into(),
                        since: held.since,
                    })
                    .collect(),
                recovery_codes_left: *recovery_codes_left,
                preferred_way: (*preferred_way).into(),
                picture: picture.as_ref().map(ToString::to_string),
                language: language.map(|language| language.tag().to_owned()),
                pending_deletion: pending_deletion.map(Into::into),
                delete_comments: *delete_comments,
                gone: *gone,
            },
        }
    }
}

#[derive(Debug)]
struct UnreadableAccountEvent;

fn readable(
    email: &str,
    name: &str,
) -> Result<(EmailAddress, AccountName), UnreadableAccountEvent> {
    Ok((
        EmailAddress::new(email).map_err(|_| UnreadableAccountEvent)?,
        AccountName::new(name).map_err(|_| UnreadableAccountEvent)?,
    ))
}

fn readable_picture(picture: &str) -> Result<PictureId, UnreadableAccountEvent> {
    PictureId::new(picture).map_err(|_| UnreadableAccountEvent)
}

fn readable_language(language: &str) -> Result<Language, UnreadableAccountEvent> {
    Language::told(language).ok_or(UnreadableAccountEvent)
}

fn readable_reason(reason: &str) -> Result<LockReason, UnreadableAccountEvent> {
    LockReason::new(reason).map_err(|_| UnreadableAccountEvent)
}

fn readable_key(key: &str, name: &str) -> Result<(KeyId, KeyName), UnreadableAccountEvent> {
    Ok((
        key.parse().map_err(|_| UnreadableAccountEvent)?,
        KeyName::new(name).map_err(|_| UnreadableAccountEvent)?,
    ))
}

impl TryFrom<StoredAccountEvent> for AccountEvent {
    type Error = UnreadableAccountEvent;

    fn try_from(stored: StoredAccountEvent) -> Result<Self, Self::Error> {
        Ok(match stored {
            StoredAccountEvent::SignedUp { email, name } => {
                let (email, name) = readable(&email, &name)?;
                Self::SignedUp { email, name }
            }
            StoredAccountEvent::SignedUpByInvitation { email, name } => {
                let (email, name) = readable(&email, &name)?;
                Self::SignedUpByInvitation { email, name }
            }
            StoredAccountEvent::EmailVerified => Self::EmailVerified,
            StoredAccountEvent::PasswordReset => Self::PasswordReset,
            StoredAccountEvent::BecameOperator => Self::BecameOperator,
            StoredAccountEvent::StoppedBeingOperator => Self::StoppedBeingOperator,
            StoredAccountEvent::Locked { kind, reason } => Self::Locked {
                kind: kind.into(),
                reason: readable_reason(&reason)?,
            },
            StoredAccountEvent::Unlocked { kind } => Self::Unlocked { kind: kind.into() },
            StoredAccountEvent::InvitationDeclined { invitation, reason } => {
                Self::InvitationDeclined {
                    invitation,
                    reason: reason.into(),
                }
            }
            StoredAccountEvent::InvitationTakenUp { invitation } => {
                Self::InvitationTakenUp { invitation }
            }
            StoredAccountEvent::TotpAdded => Self::TotpAdded,
            StoredAccountEvent::RecoveryCodesDrawn => Self::RecoveryCodesDrawn,
            StoredAccountEvent::RecoveryCodeUsed => Self::RecoveryCodeUsed,
            StoredAccountEvent::TotpRemoved => Self::TotpRemoved,
            StoredAccountEvent::KeyAdded { key, name, role } => {
                let (key, name) = readable_key(&key, &name)?;
                Self::KeyAdded {
                    key,
                    name,
                    role: role.into(),
                }
            }
            StoredAccountEvent::KeyRenamed { key, name } => {
                let (key, name) = readable_key(&key, &name)?;
                Self::KeyRenamed { key, name }
            }
            StoredAccountEvent::KeyRemoved { key } => Self::KeyRemoved {
                key: key.parse().map_err(|_| UnreadableAccountEvent)?,
            },
            StoredAccountEvent::KeyDemoted { key } => Self::KeyDemoted {
                key: key.parse().map_err(|_| UnreadableAccountEvent)?,
            },
            StoredAccountEvent::PreferredWayChosen { way } => {
                Self::PreferredWayChosen { way: way.into() }
            }
            StoredAccountEvent::PictureChanged {
                picture,
                previous,
                drop_previous,
            } => Self::PictureChanged {
                picture: readable_picture(&picture)?,
                previous: previous.as_deref().map(readable_picture).transpose()?,
                drop_previous,
            },
            StoredAccountEvent::PictureRemoved { picture, drop } => Self::PictureRemoved {
                picture: readable_picture(&picture)?,
                drop,
            },
            StoredAccountEvent::LanguageChosen { language } => Self::LanguageChosen {
                language: readable_language(&language)?,
            },
            StoredAccountEvent::DeletionAsked {
                until,
                by,
                delete_comments,
            } => Self::DeletionAsked {
                until,
                by: by.into(),
                delete_comments,
            },
            StoredAccountEvent::DeletionCalledOff => Self::DeletionCalledOff,
            StoredAccountEvent::Deleted { delete_comments } => Self::Deleted { delete_comments },
            StoredAccountEvent::Snapshotted {
                email,
                name,
                verified,
                signed_up_at,
                sessions_since,
                operator,
                locks,
                totp,
                keys,
                recovery_codes_left,
                preferred_way,
                picture,
                language,
                pending_deletion,
                delete_comments,
                gone,
            } => {
                let (email, name) = readable(&email, &name)?;
                let keys = keys
                    .into_iter()
                    .map(
                        |StoredKey {
                             key,
                             name,
                             role,
                             since,
                         }| {
                            let (key, name) = readable_key(&key, &name)?;
                            Ok((
                                key,
                                Key {
                                    name,
                                    role: role.into(),
                                    since,
                                },
                            ))
                        },
                    )
                    .collect::<Result<BTreeMap<_, _>, _>>()?;
                let locks = locks
                    .into_iter()
                    .map(
                        |StoredLock {
                             kind,
                             reason,
                             since,
                         }| {
                            Ok((
                                kind.into(),
                                Lock {
                                    reason: readable_reason(&reason)?,
                                    since,
                                },
                            ))
                        },
                    )
                    .collect::<Result<BTreeMap<_, _>, _>>()?;
                Self::Snapshotted {
                    email,
                    name,
                    verified,
                    signed_up_at,
                    sessions_since,
                    operator,
                    locks,
                    totp: totp.map(Into::into),
                    keys,
                    recovery_codes_left,
                    preferred_way: preferred_way.into(),
                    picture: picture.as_deref().map(readable_picture).transpose()?,
                    language: language.as_deref().map(readable_language).transpose()?,
                    pending_deletion: pending_deletion.map(Into::into),
                    delete_comments,
                    gone,
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::Duration;

    use super::*;

    fn round_trip(event: AccountEvent) -> AccountEvent {
        let codec = codec();

        (codec.event)((codec.body)(&event)).expect("what we just wrote should be readable")
    }

    fn ada() -> (EmailAddress, AccountName) {
        (
            EmailAddress::new("ada@example.com").expect("a plain address"),
            AccountName::new("Ada").expect("a plain name"),
        )
    }

    #[test]
    fn every_event_survives_the_journey_through_the_column() {
        // given: an address and a name
        let (email, name) = ada();

        // expect: every event is read back as it was written
        for event in [
            AccountEvent::SignedUp {
                email: email.clone(),
                name: name.clone(),
            },
            AccountEvent::SignedUpByInvitation {
                email: email.clone(),
                name: name.clone(),
            },
            AccountEvent::EmailVerified,
            AccountEvent::PasswordReset,
            AccountEvent::BecameOperator,
            AccountEvent::StoppedBeingOperator,
            AccountEvent::Locked {
                kind: LockKind::Operator,
                reason: LockReason::new("Sent spam.").expect("a plain reason"),
            },
            AccountEvent::Unlocked {
                kind: LockKind::Operator,
            },
            AccountEvent::InvitationDeclined {
                invitation: "invitation_1".to_owned(),
                reason: DeclineReason::AddressHasAccount,
            },
            AccountEvent::InvitationDeclined {
                invitation: "invitation_1".to_owned(),
                reason: DeclineReason::TurnedDown,
            },
            AccountEvent::InvitationTakenUp {
                invitation: "invitation_1".to_owned(),
            },
            AccountEvent::TotpAdded,
            AccountEvent::RecoveryCodesDrawn,
            AccountEvent::RecoveryCodeUsed,
            AccountEvent::TotpRemoved,
            AccountEvent::KeyAdded {
                key: KeyId::generate(OffsetDateTime::UNIX_EPOCH + Duration::seconds(5_000)),
                name: KeyName::new("YubiKey blue").expect("a plain name"),
                role: KeyRole::SecondFactor,
            },
            AccountEvent::KeyRenamed {
                key: KeyId::generate(OffsetDateTime::UNIX_EPOCH + Duration::seconds(5_000)),
                name: KeyName::new("Keyring").expect("a plain name"),
            },
            AccountEvent::KeyRemoved {
                key: KeyId::generate(OffsetDateTime::UNIX_EPOCH + Duration::seconds(5_000)),
            },
            AccountEvent::KeyDemoted {
                key: KeyId::generate(OffsetDateTime::UNIX_EPOCH + Duration::seconds(5_000)),
            },
            AccountEvent::PreferredWayChosen {
                way: PreferredWay::Chosen(SecondStepWay::Totp),
            },
            AccountEvent::PreferredWayChosen {
                way: PreferredWay::LastUsed,
            },
            AccountEvent::PictureChanged {
                picture: PictureId::new("asset_2").expect("a plain id"),
                previous: Some(PictureId::new("asset_1").expect("a plain id")),
                drop_previous: true,
            },
            AccountEvent::PictureChanged {
                picture: PictureId::new("asset_1").expect("a plain id"),
                previous: None,
                drop_previous: false,
            },
            AccountEvent::PictureRemoved {
                picture: PictureId::new("asset_2").expect("a plain id"),
                drop: false,
            },
            AccountEvent::LanguageChosen {
                language: Language::German,
            },
            AccountEvent::LanguageChosen {
                language: Language::Portuguese,
            },
            AccountEvent::DeletionAsked {
                until: OffsetDateTime::UNIX_EPOCH + Duration::seconds(6_000),
                by: DeletionAskedBy::Holder,
                delete_comments: true,
            },
            AccountEvent::DeletionAsked {
                until: OffsetDateTime::UNIX_EPOCH + Duration::seconds(6_000),
                by: DeletionAskedBy::Operator,
                delete_comments: false,
            },
            AccountEvent::DeletionCalledOff,
            AccountEvent::Deleted {
                delete_comments: false,
            },
            AccountEvent::Deleted {
                delete_comments: true,
            },
            AccountEvent::Snapshotted {
                email,
                name,
                verified: true,
                signed_up_at: OffsetDateTime::UNIX_EPOCH + Duration::seconds(1_000),
                sessions_since: Some(OffsetDateTime::UNIX_EPOCH + Duration::seconds(2_000)),
                operator: true,
                locks: BTreeMap::from([(
                    LockKind::Operator,
                    Lock {
                        reason: LockReason::new("Sent spam.").expect("a plain reason"),
                        since: OffsetDateTime::UNIX_EPOCH + Duration::seconds(3_000),
                    },
                )]),
                totp: Some(Totp {
                    since: OffsetDateTime::UNIX_EPOCH + Duration::seconds(4_000),
                }),
                keys: BTreeMap::from([(
                    KeyId::generate(OffsetDateTime::UNIX_EPOCH + Duration::seconds(5_000)),
                    Key {
                        name: KeyName::new("MacBook").expect("a plain name"),
                        role: KeyRole::Primary,
                        since: OffsetDateTime::UNIX_EPOCH + Duration::seconds(5_000),
                    },
                )]),
                recovery_codes_left: 7,
                preferred_way: PreferredWay::Chosen(SecondStepWay::Key),
                picture: Some(PictureId::new("asset_2").expect("a plain id")),
                language: Some(Language::French),
                pending_deletion: Some(PendingDeletion {
                    until: OffsetDateTime::UNIX_EPOCH + Duration::seconds(6_000),
                    asked_by: DeletionAskedBy::Operator,
                }),
                delete_comments: true,
                gone: false,
            },
        ] {
            assert_eq!(round_trip(event.clone()), event);
        }
    }

    #[test]
    fn a_stored_address_or_name_the_domain_would_refuse_reads_as_nothing() {
        // expect: no event is read of a stored address, name or reason that is refused
        for refused in [
            json!({ "SignedUp": { "email": "ada", "name": "Ada" } }),
            json!({ "SignedUp": { "email": "ada@example.com", "name": "  " } }),
            json!({ "SignedUpByInvitation": { "email": "ada", "name": "Ada" } }),
            json!({ "SignedUpByInvitation": { "email": "ada@example.com", "name": "  " } }),
            json!({ "Locked": { "kind": "operator", "reason": " " } }),
            json!({ "LanguageChosen": { "language": "it" } }),
            json!({ "Snapshotted": { "email": "ada@example.com", "name": "Ada", "verified": true, "signed_up_at": "1970-01-01T00:16:40Z", "operator": false, "locks": [{ "kind": "operator", "reason": " ", "since": "1970-01-01T00:16:40Z" }] } }),
            json!({ "Snapshotted": { "email": "ada", "name": "Ada", "verified": true, "signed_up_at": "1970-01-01T00:16:40Z" } }),
            json!({ "Snapshotted": { "email": "ada@example.com", "name": " ", "verified": true, "signed_up_at": "1970-01-01T00:16:40Z" } }),
        ] {
            assert!((codec().event)(refused.clone()).is_none(), "{refused}");
        }
    }

    #[test]
    fn a_language_is_stored_by_its_tag() {
        // when: a language chosen is written
        let written = (codec().body)(&AccountEvent::LanguageChosen {
            language: Language::Portuguese,
        });

        // then: it is stored by its tag
        assert_eq!(written["LanguageChosen"]["language"], json!("pt-BR"));
    }

    #[test]
    fn a_reason_for_declining_is_stored_by_a_name_a_human_can_read() {
        // when: an invitation declined for each reason is written
        for (reason, stored) in [
            (DeclineReason::AddressHasAccount, "address-has-account"),
            (DeclineReason::TurnedDown, "turned-down"),
        ] {
            let written = (codec().body)(&AccountEvent::InvitationDeclined {
                invitation: "invitation_1".to_owned(),
                reason,
            });

            // then: the reason is stored by its readable name
            assert_eq!(written["InvitationDeclined"]["reason"], json!(stored));
        }
    }

    #[test]
    fn a_snapshots_moment_is_stored_in_a_shape_a_human_can_read() {
        // when: a snapshot is written
        let (email, name) = ada();
        let written = (codec().body)(&AccountEvent::Snapshotted {
            email,
            name,
            verified: false,
            signed_up_at: OffsetDateTime::UNIX_EPOCH + Duration::seconds(1_000),
            sessions_since: Some(OffsetDateTime::UNIX_EPOCH + Duration::seconds(2_000)),
            operator: false,
            locks: BTreeMap::new(),
            totp: None,
            keys: BTreeMap::new(),
            recovery_codes_left: 0,
            preferred_way: PreferredWay::LastUsed,
            picture: None,
            language: None,
            pending_deletion: None,
            delete_comments: false,
            gone: false,
        });

        // then: its moment of signing up is stored as a readable date
        assert_eq!(
            written["Snapshotted"]["signed_up_at"],
            json!("1970-01-01T00:16:40Z")
        );
    }
}
