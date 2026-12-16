use std::collections::BTreeMap;

use eventsourcing::{Agent, Aggregate, AggregateType, Event, EventMetadata, EventName, Version};
use thiserror::Error;
use time::OffsetDateTime;

use crate::decline::DeclineReason;
use crate::deletion::{DeletionAskedBy, PendingDeletion};
use crate::key::{Key, KeyId, KeyName, KeyRole};
use crate::lock::{Lock, LockKind, LockReason};
use crate::name::AccountName;
use crate::picture::PictureId;
use crate::recovery_code::RecoveryCode;
use crate::second_factor::{PreferredWay, SecondFactor, SecondStepWay, Totp};
use crate::session::Stage;
use email::EmailAddress;
use speech::Language;

pub const KIND: AggregateType = AggregateType::of("account");

const SIGNED_UP: EventName = EventName::of("SIGNED_UP");
const SIGNED_UP_BY_INVITATION: EventName = EventName::of("SIGNED_UP_BY_INVITATION");
const INVITATION_DECLINED: EventName = EventName::of("INVITATION_DECLINED");
const INVITATION_TAKEN_UP: EventName = EventName::of("INVITATION_TAKEN_UP");
const EMAIL_VERIFIED: EventName = EventName::of("EMAIL_VERIFIED");
const PASSWORD_RESET: EventName = EventName::of("PASSWORD_RESET");
const BECAME_OPERATOR: EventName = EventName::of("BECAME_OPERATOR");
const STOPPED_BEING_OPERATOR: EventName = EventName::of("STOPPED_BEING_OPERATOR");
const LOCKED: EventName = EventName::of("LOCKED");
const UNLOCKED: EventName = EventName::of("UNLOCKED");
const TOTP_ADDED: EventName = EventName::of("TOTP_ADDED");
const RECOVERY_CODES_DRAWN: EventName = EventName::of("RECOVERY_CODES_DRAWN");
const RECOVERY_CODE_USED: EventName = EventName::of("RECOVERY_CODE_USED");
const TOTP_REMOVED: EventName = EventName::of("TOTP_REMOVED");
const KEY_ADDED: EventName = EventName::of("KEY_ADDED");
const KEY_RENAMED: EventName = EventName::of("KEY_RENAMED");
const KEY_REMOVED: EventName = EventName::of("KEY_REMOVED");
const KEY_DEMOTED: EventName = EventName::of("KEY_DEMOTED");
const PREFERRED_WAY_CHOSEN: EventName = EventName::of("PREFERRED_WAY_CHOSEN");
const PICTURE_CHANGED: EventName = EventName::of("PICTURE_CHANGED");
const PICTURE_REMOVED: EventName = EventName::of("PICTURE_REMOVED");
const LANGUAGE_CHOSEN: EventName = EventName::of("LANGUAGE_CHOSEN");
const DELETION_ASKED: EventName = EventName::of("DELETION_ASKED");
const DELETION_CALLED_OFF: EventName = EventName::of("DELETION_CALLED_OFF");
const DELETED: EventName = EventName::of("DELETED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountCommand {
    SignUp(EmailAddress, AccountName),
    SignUpByInvitation {
        email: EmailAddress,
        name: AccountName,
        invitation: String,
    },
    Verify,
    ResetPassword,
    BecomeOperator,
    StopBeingOperator,
    Lock(LockKind, LockReason),
    Unlock(LockKind),
    DeclineInvitation {
        invitation: String,
        reason: DeclineReason,
    },
    TakeUpInvitation {
        invitation: String,
    },
    AddTotp,
    DrawRecoveryCodes,
    UseRecoveryCode,
    RemoveTotp,
    AddKey {
        key: KeyId,
        name: KeyName,
        role: KeyRole,
    },
    RenameKey {
        key: KeyId,
        name: KeyName,
    },
    RemoveKey {
        key: KeyId,
    },
    DemoteKey {
        key: KeyId,
    },
    ChoosePreferredWay(PreferredWay),
    /// Shows another image as the account's picture.
    /// `drop_previous` tells that the image shown before is not wanted any more.
    ChangePicture {
        picture: PictureId,
        drop_previous: bool,
    },
    /// Shows no picture any more.
    /// `drop` tells that the image is not wanted any more.
    RemovePicture {
        drop: bool,
    },
    /// Speaks another language, which the account's mails go out in.
    ChooseLanguage(Language),
    /// Asks for the account to be deleted once `until` comes; its holder may ask for their comments to go with it.
    AskDeletion {
        until: OffsetDateTime,
        by: DeletionAskedBy,
        delete_comments: bool,
    },
    CallOffDeletion {
        by: DeletionAskedBy,
    },
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountEvent {
    SignedUp {
        email: EmailAddress,
        name: AccountName,
    },
    SignedUpByInvitation {
        email: EmailAddress,
        name: AccountName,
    },
    EmailVerified,
    PasswordReset,
    BecameOperator,
    StoppedBeingOperator,
    Locked {
        kind: LockKind,
        reason: LockReason,
    },
    Unlocked {
        kind: LockKind,
    },
    InvitationDeclined {
        invitation: String,
        reason: DeclineReason,
    },
    InvitationTakenUp {
        invitation: String,
    },
    TotpAdded,
    RecoveryCodesDrawn,
    RecoveryCodeUsed,
    TotpRemoved,
    KeyAdded {
        key: KeyId,
        name: KeyName,
        role: KeyRole,
    },
    KeyRenamed {
        key: KeyId,
        name: KeyName,
    },
    KeyRemoved {
        key: KeyId,
    },
    KeyDemoted {
        key: KeyId,
    },
    PreferredWayChosen {
        way: PreferredWay,
    },
    PictureChanged {
        picture: PictureId,
        previous: Option<PictureId>,
        drop_previous: bool,
    },
    PictureRemoved {
        picture: PictureId,
        drop: bool,
    },
    LanguageChosen {
        language: Language,
    },
    DeletionAsked {
        until: OffsetDateTime,
        by: DeletionAskedBy,
        delete_comments: bool,
    },
    DeletionCalledOff,
    /// The account is deleted for good; where its holder asked for it, its comments are to be deleted too.
    Deleted {
        delete_comments: bool,
    },
    Snapshotted {
        email: EmailAddress,
        name: AccountName,
        verified: bool,
        signed_up_at: OffsetDateTime,
        sessions_since: Option<OffsetDateTime>,
        operator: bool,
        locks: BTreeMap<LockKind, Lock>,
        totp: Option<Totp>,
        keys: BTreeMap<KeyId, Key>,
        recovery_codes_left: usize,
        preferred_way: PreferredWay,
        picture: Option<PictureId>,
        language: Option<Language>,
        pending_deletion: Option<PendingDeletion>,
        delete_comments: bool,
        gone: bool,
    },
}

/// Personal data: the account's email address, name and picture.
/// It also keeps the names of its keys, and why an operator locked it.
/// Kept so that its holder can sign in and be known by name.
/// Cleaned up: `sweep-deleted-accounts` deletes it thirty days after its deletion was asked for.
/// The address and the name are then replaced, and the events compacted into one snapshot.
/// That snapshot keeps the sign-up time for good, but no name or address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    email: EmailAddress,
    name: AccountName,
    verified: bool,
    signed_up_at: OffsetDateTime,
    sessions_since: Option<OffsetDateTime>,
    operator: bool,
    locks: BTreeMap<LockKind, Lock>,
    totp: Option<Totp>,
    keys: BTreeMap<KeyId, Key>,
    recovery_codes_left: usize,
    preferred_way: PreferredWay,
    picture: Option<PictureId>,
    language: Option<Language>,
    pending_deletion: Option<PendingDeletion>,
    /// Whether its holder asked for their comments to be deleted with it, while its deletion is pending.
    delete_comments: bool,
    gone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AccountError {
    #[error("an account must be signed up before anything else can happen to it")]
    NotSignedUpYet,
    #[error("an account cannot be signed up twice")]
    AlreadySignedUp,
    #[error("an account must have its address verified before it can become an operator")]
    NotVerifiedYet,
    #[error("an operator cannot be locked; the role is to be taken away first")]
    OperatorCannotBeLocked,
    #[error("a locked account cannot become an operator")]
    LockedCannotBecomeOperator,
    #[error("the account has no second factor")]
    NoSecondFactor,
    #[error("the account has no recovery code left")]
    NoRecoveryCodeLeft,
    #[error("the account holds a key by that id already")]
    KeyAlreadyAdded,
    #[error("the account holds no key by that id")]
    NoSuchKey,
    #[error("another key of the account has that name")]
    KeyNameTaken,
    #[error("an account holds at most {} keys", Account::MOST_KEYS)]
    TooManyKeys,
    #[error(
        "the operator asked for this account to be deleted, and only the operator calls it off"
    )]
    DeletionAskedByTheOperator,
    #[error("this account was deleted")]
    Gone,
    #[error("nobody asked for this account to be deleted")]
    NotAskedToBeDeleted,
}

impl Account {
    pub const MOST_KEYS: usize = 20;

    pub fn email(&self) -> &EmailAddress {
        &self.email
    }

    pub fn name(&self) -> &AccountName {
        &self.name
    }

    pub fn is_verified(&self) -> bool {
        self.verified
    }

    pub fn is_operator(&self) -> bool {
        self.operator
    }

    pub fn locks(&self) -> &BTreeMap<LockKind, Lock> {
        &self.locks
    }

    pub fn second_factor(&self) -> Option<SecondFactor> {
        let second_step_keys = self
            .keys
            .values()
            .filter(|key| key.role == KeyRole::SecondFactor)
            .map(|key| key.since);

        self.totp
            .map(|totp| totp.since)
            .into_iter()
            .chain(second_step_keys)
            .min()
            .map(|since| SecondFactor {
                since,
                recovery_codes_left: self.recovery_codes_left,
                answered_by_totp: self.totp.is_some(),
                answered_by_key: self
                    .keys
                    .values()
                    .any(|key| key.role == KeyRole::SecondFactor),
            })
    }

    /// Whether a key can answer the second step, so that TOTP is not the only way.
    pub fn answers_second_step_without_totp(&self) -> bool {
        self.keys
            .values()
            .any(|key| key.role == KeyRole::SecondFactor)
    }

    /// Whether TOTP or another key can still answer the second step without this key.
    pub fn answers_second_step_without_key(&self, removed: &KeyId) -> bool {
        self.totp.is_some()
            || self
                .keys
                .iter()
                .any(|(key, held)| key != removed && held.role == KeyRole::SecondFactor)
    }

    pub fn preferred_way(&self) -> PreferredWay {
        self.preferred_way
    }

    /// The image the account shows as its picture, if it shows one.
    pub fn picture(&self) -> Option<&PictureId> {
        self.picture.as_ref()
    }

    /// The language the account speaks, once it chose one.
    pub fn language(&self) -> Option<Language> {
        self.language
    }

    /// The way the second step is asked for first.
    ///
    /// This is the way the account chose, or the way that answered last if the account prefers that.
    /// That way is used only as long as it still works.
    /// Otherwise a key is asked for if there is one, else the app.
    pub fn asked_way(&self, answered_last: Option<SecondStepWay>) -> Option<SecondStepWay> {
        let answers = |way: &SecondStepWay| match way {
            SecondStepWay::Totp => self.totp.is_some(),
            SecondStepWay::Key => self.answers_second_step_without_totp(),
        };
        let wished = match self.preferred_way {
            PreferredWay::Chosen(way) => Some(way),
            PreferredWay::LastUsed => answered_last,
        };

        wished.filter(answers).or_else(|| {
            [SecondStepWay::Key, SecondStepWay::Totp]
                .into_iter()
                .find(answers)
        })
    }

    pub fn keys(&self) -> &BTreeMap<KeyId, Key> {
        &self.keys
    }

    pub fn totp(&self) -> Option<Totp> {
        self.totp
    }

    /// Whether the account may not sign in normally.
    /// This is the case if an operator locked it, if its deletion was asked for, or if it was deleted.
    pub fn is_locked(&self) -> bool {
        !self.locks.is_empty() || self.pending_deletion.is_some() || self.gone
    }

    /// Whether the account was deleted.
    /// Only its id is left, nothing about the person who held it.
    pub fn is_gone(&self) -> bool {
        self.gone
    }

    pub fn pending_deletion(&self) -> Option<PendingDeletion> {
        self.pending_deletion
    }

    /// Whether an operator locked the account.
    /// Nobody can sign in to a locked account at all.
    /// This differs from an account whose deletion was asked for: it can still be signed in to, but only to keep it.
    pub fn is_locked_by_the_operator(&self) -> bool {
        !self.locks.is_empty() || self.gone
    }

    /// The stage a session opens at, once every step of signing in is answered.
    /// Normally this is signed in.
    /// For an account whose deletion was asked for, the session may only keep the account or sign out.
    pub fn signs_in_to(&self) -> Stage {
        if self.pending_deletion.is_some() {
            Stage::DeletionPending
        } else {
            Stage::SignedIn
        }
    }

    pub fn signed_up_at(&self) -> OffsetDateTime {
        self.signed_up_at
    }

    pub fn counts_session_begun(&self, begun: OffsetDateTime) -> bool {
        self.sessions_since.is_none_or(|since| begun >= since)
    }
}

impl Event for AccountEvent {
    fn name(&self) -> EventName {
        match self {
            Self::SignedUp { .. } => SIGNED_UP,
            Self::SignedUpByInvitation { .. } => SIGNED_UP_BY_INVITATION,
            Self::EmailVerified => EMAIL_VERIFIED,
            Self::PasswordReset => PASSWORD_RESET,
            Self::BecameOperator => BECAME_OPERATOR,
            Self::StoppedBeingOperator => STOPPED_BEING_OPERATOR,
            Self::Locked { .. } => LOCKED,
            Self::Unlocked { .. } => UNLOCKED,
            Self::InvitationDeclined { .. } => INVITATION_DECLINED,
            Self::InvitationTakenUp { .. } => INVITATION_TAKEN_UP,
            Self::TotpAdded => TOTP_ADDED,
            Self::RecoveryCodesDrawn => RECOVERY_CODES_DRAWN,
            Self::RecoveryCodeUsed => RECOVERY_CODE_USED,
            Self::TotpRemoved => TOTP_REMOVED,
            Self::KeyAdded { .. } => KEY_ADDED,
            Self::KeyRenamed { .. } => KEY_RENAMED,
            Self::KeyRemoved { .. } => KEY_REMOVED,
            Self::KeyDemoted { .. } => KEY_DEMOTED,
            Self::PreferredWayChosen { .. } => PREFERRED_WAY_CHOSEN,
            Self::PictureChanged { .. } => PICTURE_CHANGED,
            Self::PictureRemoved { .. } => PICTURE_REMOVED,
            Self::LanguageChosen { .. } => LANGUAGE_CHOSEN,
            Self::DeletionAsked { .. } => DELETION_ASKED,
            Self::DeletionCalledOff => DELETION_CALLED_OFF,
            Self::Deleted { .. } => DELETED,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        Version::ZERO
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }
}

impl Aggregate for Account {
    type Command = AccountCommand;
    type Event = AccountEvent;
    type Error = AccountError;

    const KIND: AggregateType = KIND;

    fn begin(command: AccountCommand, _agent: &Agent) -> Result<Vec<AccountEvent>, AccountError> {
        match command {
            AccountCommand::SignUp(email, name) => Ok(vec![AccountEvent::SignedUp { email, name }]),
            AccountCommand::SignUpByInvitation {
                email,
                name,
                invitation,
            } => Ok(vec![
                AccountEvent::SignedUpByInvitation { email, name },
                AccountEvent::InvitationTakenUp { invitation },
            ]),
            AccountCommand::Verify
            | AccountCommand::ResetPassword
            | AccountCommand::BecomeOperator
            | AccountCommand::StopBeingOperator
            | AccountCommand::Lock(..)
            | AccountCommand::Unlock(_)
            | AccountCommand::DeclineInvitation { .. }
            | AccountCommand::TakeUpInvitation { .. }
            | AccountCommand::AddTotp
            | AccountCommand::DrawRecoveryCodes
            | AccountCommand::UseRecoveryCode
            | AccountCommand::RemoveTotp
            | AccountCommand::AddKey { .. }
            | AccountCommand::RenameKey { .. }
            | AccountCommand::RemoveKey { .. }
            | AccountCommand::DemoteKey { .. }
            | AccountCommand::ChoosePreferredWay(_)
            | AccountCommand::ChangePicture { .. }
            | AccountCommand::RemovePicture { .. }
            | AccountCommand::ChooseLanguage(_)
            | AccountCommand::AskDeletion { .. }
            | AccountCommand::CallOffDeletion { .. }
            | AccountCommand::Delete => Err(AccountError::NotSignedUpYet),
        }
    }

    fn from_first(event: &AccountEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            AccountEvent::SignedUp { email, name } => Some(Self {
                email: email.clone(),
                name: name.clone(),
                verified: false,
                signed_up_at: metadata.occurred_at,
                sessions_since: None,
                operator: false,
                locks: BTreeMap::new(),
                totp: None,
                keys: BTreeMap::new(),
                recovery_codes_left: 0,
                preferred_way: PreferredWay::default(),
                picture: None,
                language: None,
                pending_deletion: None,
                delete_comments: false,
                gone: false,
            }),
            AccountEvent::SignedUpByInvitation { email, name } => Some(Self {
                email: email.clone(),
                name: name.clone(),
                verified: true,
                signed_up_at: metadata.occurred_at,
                sessions_since: None,
                operator: false,
                locks: BTreeMap::new(),
                totp: None,
                keys: BTreeMap::new(),
                recovery_codes_left: 0,
                preferred_way: PreferredWay::default(),
                picture: None,
                language: None,
                pending_deletion: None,
                delete_comments: false,
                gone: false,
            }),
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
            } => Some(Self {
                email: email.clone(),
                name: name.clone(),
                verified: *verified,
                signed_up_at: *signed_up_at,
                sessions_since: *sessions_since,
                operator: *operator,
                locks: locks.clone(),
                totp: *totp,
                keys: keys.clone(),
                recovery_codes_left: *recovery_codes_left,
                preferred_way: *preferred_way,
                picture: picture.clone(),
                language: *language,
                pending_deletion: *pending_deletion,
                delete_comments: *delete_comments,
                gone: *gone,
            }),
            AccountEvent::EmailVerified
            | AccountEvent::PasswordReset
            | AccountEvent::BecameOperator
            | AccountEvent::StoppedBeingOperator
            | AccountEvent::Locked { .. }
            | AccountEvent::Unlocked { .. }
            | AccountEvent::InvitationDeclined { .. }
            | AccountEvent::InvitationTakenUp { .. }
            | AccountEvent::TotpAdded
            | AccountEvent::RecoveryCodesDrawn
            | AccountEvent::RecoveryCodeUsed
            | AccountEvent::TotpRemoved
            | AccountEvent::KeyAdded { .. }
            | AccountEvent::KeyRenamed { .. }
            | AccountEvent::KeyRemoved { .. }
            | AccountEvent::KeyDemoted { .. }
            | AccountEvent::PreferredWayChosen { .. }
            | AccountEvent::PictureChanged { .. }
            | AccountEvent::PictureRemoved { .. }
            | AccountEvent::LanguageChosen { .. }
            | AccountEvent::DeletionAsked { .. }
            | AccountEvent::DeletionCalledOff
            | AccountEvent::Deleted { .. } => None,
        }
    }

    fn decide(
        &self,
        command: AccountCommand,
        _agent: &Agent,
    ) -> Result<Vec<AccountEvent>, AccountError> {
        if self.gone {
            return match command {
                AccountCommand::Delete => Ok(vec![]),
                _ => Err(AccountError::Gone),
            };
        }
        match command {
            AccountCommand::SignUp(..) | AccountCommand::SignUpByInvitation { .. } => {
                Err(AccountError::AlreadySignedUp)
            }
            AccountCommand::Verify => {
                if self.verified {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::EmailVerified])
            }
            AccountCommand::ResetPassword => {
                if self.verified {
                    return Ok(vec![AccountEvent::PasswordReset]);
                }

                Ok(vec![
                    AccountEvent::EmailVerified,
                    AccountEvent::PasswordReset,
                ])
            }
            AccountCommand::BecomeOperator => {
                if !self.verified {
                    return Err(AccountError::NotVerifiedYet);
                }
                if self.operator {
                    return Ok(vec![]);
                }
                if self.is_locked() {
                    return Err(AccountError::LockedCannotBecomeOperator);
                }

                Ok(vec![AccountEvent::BecameOperator])
            }
            AccountCommand::StopBeingOperator => {
                if !self.operator {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::StoppedBeingOperator])
            }
            AccountCommand::Lock(kind, reason) => {
                if self.operator {
                    return Err(AccountError::OperatorCannotBeLocked);
                }
                if self.locks.contains_key(&kind) {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::Locked { kind, reason }])
            }
            AccountCommand::Unlock(kind) => {
                if !self.locks.contains_key(&kind) {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::Unlocked { kind }])
            }
            AccountCommand::DeclineInvitation { invitation, reason } => {
                Ok(vec![AccountEvent::InvitationDeclined {
                    invitation,
                    reason,
                }])
            }
            AccountCommand::TakeUpInvitation { invitation } => {
                Ok(vec![AccountEvent::InvitationTakenUp { invitation }])
            }
            AccountCommand::AddTotp => Ok(vec![
                AccountEvent::TotpAdded,
                AccountEvent::RecoveryCodesDrawn,
            ]),
            AccountCommand::DrawRecoveryCodes => {
                if self.second_factor().is_none() {
                    return Err(AccountError::NoSecondFactor);
                }

                Ok(vec![AccountEvent::RecoveryCodesDrawn])
            }
            AccountCommand::UseRecoveryCode => {
                if self.second_factor().is_none() {
                    return Err(AccountError::NoSecondFactor);
                }
                if self.recovery_codes_left == 0 {
                    return Err(AccountError::NoRecoveryCodeLeft);
                }

                Ok(vec![AccountEvent::RecoveryCodeUsed])
            }
            AccountCommand::RemoveTotp => {
                if self.totp.is_none() {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::TotpRemoved])
            }
            AccountCommand::AddKey { key, name, role } => {
                if self.keys.contains_key(&key) {
                    return Err(AccountError::KeyAlreadyAdded);
                }
                if self.keys.len() >= Self::MOST_KEYS {
                    return Err(AccountError::TooManyKeys);
                }
                if self.names_a_key(&name) {
                    return Err(AccountError::KeyNameTaken);
                }
                let first_second_factor =
                    role == KeyRole::SecondFactor && self.second_factor().is_none();
                let added = AccountEvent::KeyAdded { key, name, role };

                Ok(if first_second_factor {
                    vec![added, AccountEvent::RecoveryCodesDrawn]
                } else {
                    vec![added]
                })
            }
            AccountCommand::RenameKey { key, name } => {
                let Some(held) = self.keys.get(&key) else {
                    return Err(AccountError::NoSuchKey);
                };
                if held.name == name {
                    return Ok(vec![]);
                }
                if self.names_a_key(&name) {
                    return Err(AccountError::KeyNameTaken);
                }

                Ok(vec![AccountEvent::KeyRenamed { key, name }])
            }
            AccountCommand::RemoveKey { key } => {
                if !self.keys.contains_key(&key) {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::KeyRemoved { key }])
            }
            AccountCommand::DemoteKey { key } => {
                let Some(held) = self.keys.get(&key) else {
                    return Err(AccountError::NoSuchKey);
                };
                if held.role == KeyRole::SecondFactor {
                    return Ok(vec![]);
                }
                if self.second_factor().is_none() {
                    return Ok(vec![
                        AccountEvent::KeyDemoted { key },
                        AccountEvent::RecoveryCodesDrawn,
                    ]);
                }

                Ok(vec![AccountEvent::KeyDemoted { key }])
            }
            AccountCommand::ChoosePreferredWay(way) => {
                if way == self.preferred_way {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::PreferredWayChosen { way }])
            }
            AccountCommand::ChangePicture {
                picture,
                drop_previous,
            } => {
                if self.picture.as_ref() == Some(&picture) {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::PictureChanged {
                    picture,
                    previous: self.picture.clone(),
                    drop_previous,
                }])
            }
            AccountCommand::RemovePicture { drop } => Ok(self
                .picture
                .clone()
                .map(|picture| AccountEvent::PictureRemoved { picture, drop })
                .into_iter()
                .collect()),
            AccountCommand::ChooseLanguage(language) => {
                if self.language == Some(language) {
                    return Ok(vec![]);
                }

                Ok(vec![AccountEvent::LanguageChosen { language }])
            }
            AccountCommand::AskDeletion {
                until,
                by,
                delete_comments,
            } => {
                if self.pending_deletion.is_some() {
                    return Ok(vec![]);
                }
                let asked = AccountEvent::DeletionAsked {
                    until,
                    by,
                    delete_comments,
                };
                if self.operator {
                    return Ok(vec![AccountEvent::StoppedBeingOperator, asked]);
                }

                Ok(vec![asked])
            }
            AccountCommand::CallOffDeletion { by } => {
                let Some(pending) = self.pending_deletion else {
                    return Ok(vec![]);
                };
                if pending.asked_by == DeletionAskedBy::Operator && by == DeletionAskedBy::Holder {
                    return Err(AccountError::DeletionAskedByTheOperator);
                }

                Ok(vec![AccountEvent::DeletionCalledOff])
            }
            AccountCommand::Delete => {
                if self.pending_deletion.is_none() {
                    return Err(AccountError::NotAskedToBeDeleted);
                }

                Ok(vec![AccountEvent::Deleted {
                    delete_comments: self.delete_comments,
                }])
            }
        }
    }

    fn apply(&mut self, event: &AccountEvent, metadata: &EventMetadata) {
        match event {
            AccountEvent::SignedUp { .. } | AccountEvent::SignedUpByInvitation { .. } => {}
            AccountEvent::EmailVerified => self.verified = true,
            AccountEvent::PasswordReset => self.sessions_since = Some(metadata.occurred_at),
            AccountEvent::BecameOperator => self.operator = true,
            AccountEvent::StoppedBeingOperator => self.operator = false,
            AccountEvent::Locked { kind, reason } => {
                self.locks.insert(
                    *kind,
                    Lock {
                        reason: reason.clone(),
                        since: metadata.occurred_at,
                    },
                );
                self.sessions_since = Some(metadata.occurred_at);
            }
            AccountEvent::Unlocked { kind } => {
                self.locks.remove(kind);
            }
            AccountEvent::InvitationDeclined { .. } | AccountEvent::InvitationTakenUp { .. } => {}
            AccountEvent::TotpAdded => {
                self.totp = Some(Totp {
                    since: metadata.occurred_at,
                });
                self.sessions_since = Some(metadata.occurred_at);
            }
            AccountEvent::RecoveryCodesDrawn => self.recovery_codes_left = RecoveryCode::DRAWN,
            AccountEvent::RecoveryCodeUsed => {
                self.recovery_codes_left = self.recovery_codes_left.saturating_sub(1);
            }
            AccountEvent::TotpRemoved => {
                self.totp = None;
                self.sessions_since = Some(metadata.occurred_at);
            }
            AccountEvent::KeyAdded { key, name, role } => {
                self.keys.insert(
                    *key,
                    Key {
                        name: name.clone(),
                        role: *role,
                        since: metadata.occurred_at,
                    },
                );
                if *role == KeyRole::SecondFactor {
                    self.sessions_since = Some(metadata.occurred_at);
                }
            }
            AccountEvent::KeyRenamed { key, name } => {
                if let Some(held) = self.keys.get_mut(key) {
                    held.name = name.clone();
                }
            }
            AccountEvent::KeyRemoved { key } => {
                self.keys.remove(key);
                self.sessions_since = Some(metadata.occurred_at);
            }
            AccountEvent::KeyDemoted { key } => {
                if let Some(held) = self.keys.get_mut(key) {
                    held.role = KeyRole::SecondFactor;
                }
                self.sessions_since = Some(metadata.occurred_at);
            }
            AccountEvent::PreferredWayChosen { way } => self.preferred_way = *way,
            AccountEvent::PictureChanged { picture, .. } => self.picture = Some(picture.clone()),
            AccountEvent::PictureRemoved { .. } => self.picture = None,
            AccountEvent::LanguageChosen { language } => self.language = Some(*language),
            AccountEvent::DeletionAsked {
                until,
                by,
                delete_comments,
            } => {
                self.pending_deletion = Some(PendingDeletion {
                    until: *until,
                    asked_by: *by,
                });
                self.delete_comments = *delete_comments;
                self.sessions_since = Some(metadata.occurred_at);
            }
            AccountEvent::DeletionCalledOff => {
                self.pending_deletion = None;
                self.delete_comments = false;
            }
            AccountEvent::Deleted { .. } => {
                *self = Self {
                    email: gone_address(),
                    name: gone_name(),
                    verified: false,
                    signed_up_at: self.signed_up_at,
                    sessions_since: Some(metadata.occurred_at),
                    operator: false,
                    locks: BTreeMap::new(),
                    totp: None,
                    keys: BTreeMap::new(),
                    recovery_codes_left: 0,
                    preferred_way: PreferredWay::default(),
                    picture: None,
                    language: None,
                    pending_deletion: None,
                    delete_comments: false,
                    gone: true,
                };
            }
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
            } => {
                self.email = email.clone();
                self.name = name.clone();
                self.verified = *verified;
                self.signed_up_at = *signed_up_at;
                self.sessions_since = *sessions_since;
                self.operator = *operator;
                self.locks = locks.clone();
                self.totp = *totp;
                self.keys = keys.clone();
                self.recovery_codes_left = *recovery_codes_left;
                self.preferred_way = *preferred_way;
                self.picture = picture.clone();
                self.language = *language;
                self.pending_deletion = *pending_deletion;
                self.delete_comments = *delete_comments;
                self.gone = *gone;
            }
        }
    }

    fn snapshot(&self) -> AccountEvent {
        AccountEvent::Snapshotted {
            email: self.email.clone(),
            name: self.name.clone(),
            verified: self.verified,
            signed_up_at: self.signed_up_at,
            sessions_since: self.sessions_since,
            operator: self.operator,
            locks: self.locks.clone(),
            totp: self.totp,
            keys: self.keys.clone(),
            recovery_codes_left: self.recovery_codes_left,
            preferred_way: self.preferred_way,
            picture: self.picture.clone(),
            language: self.language,
            pending_deletion: self.pending_deletion,
            delete_comments: self.delete_comments,
            gone: self.gone,
        }
    }
}

/// The email address a deleted account gets.
/// Its domain is reserved so that it never exists.
fn gone_address() -> EmailAddress {
    EmailAddress::new("deleted@account.invalid").expect("a plain address")
}

fn gone_name() -> AccountName {
    AccountName::new("Deleted").expect("a plain name")
}

impl Account {
    fn names_a_key(&self, name: &KeyName) -> bool {
        self.keys.values().any(|held| held.name == *name)
    }
}
