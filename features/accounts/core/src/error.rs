use eventsourcing::ServiceError;
use ids::InvalidId;
use limits::ThrottlesError;
use mailing::Unsent;
use projects_support::ProjectsError;
use thiserror::Error;
use time::Duration;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};
use trash_keeping::TrashError;

use crate::account::AccountError;
use crate::catalog::CatalogError;
use crate::key::InvalidKeyName;
use crate::lock::InvalidLockReason;
use crate::name::InvalidAccountName;
use crate::password::InvalidPassword;
use crate::picture::InvalidPictureId;
use crate::secrets::SecretsError;
use email::InvalidEmailAddress;

#[derive(Debug, Error)]
pub enum AccountsError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error("there is nobody of this account to be seen")]
    ProfileNotThere,
    #[error(transparent)]
    InvalidEmail(#[from] InvalidEmailAddress),
    #[error(transparent)]
    InvalidName(#[from] InvalidAccountName),
    #[error(transparent)]
    InvalidPassword(#[from] InvalidPassword),
    #[error(transparent)]
    InvalidPicture(#[from] InvalidPictureId),
    #[error("a key's name: {0}")]
    InvalidKeyName(InvalidKeyName),
    #[error("{0}")]
    InvalidLockReason(InvalidLockReason),
    #[error("this is not the code that was sent")]
    CodeWrong,
    #[error("this address and password do not sign in")]
    SignInRefused,
    #[error("this address is not verified yet")]
    NotVerifiedYet,
    #[error("this account is locked")]
    Locked,
    #[error("only an operator may do this")]
    NotAnOperator,
    #[error("the last operator keeps the role")]
    LastOperator,
    #[error(transparent)]
    Trash(#[from] TrashError),
    #[error("this session was opened for no account whose deletion is pending")]
    NoDeletionPending,
    #[error("the account is the last owner of projects others are in, to hand over first: {0:?}")]
    ProjectsToHandOver(Vec<String>),
    #[error("this is not the code that makes an operator")]
    OperatorCodeWrong,
    #[error("signing up here is by invitation only")]
    SigningUpByInvitationOnly,
    #[error("this invitation's link lets nobody sign up, or not any more")]
    InvitationInvalid,
    #[error("this invitation has run out; ask for a new one")]
    InvitationExpired,
    #[error(
        "the project this invitation is into is in the trash; it can be taken up once it is restored"
    )]
    InvitationPaused,
    #[error("this invitation was sent to another address; sign in with the one it was sent to")]
    InvitationForAnotherAddress,
    #[error(
        "signing up here takes an operator's invitation, and this one came from a project's owner; ask an operator to invite you"
    )]
    InvitationNotByAnOperator,
    #[error("this address already has an account; sign in instead")]
    EmailAddressHasAccount,
    #[error("this Weaveling instance has no key to keep second factors with")]
    TotpUnavailable,
    #[error("no second factor is being set up; begin again")]
    NothingBeingSetUp,
    #[error("this is not the code the app shows")]
    TotpCodeWrong,
    #[error("this is not one of the account's recovery codes, or it was used")]
    RecoveryCodeWrong,
    #[error("no second factor is owed here; sign in first")]
    NoSecondFactorOwed,
    #[error("this account has no second factor")]
    NoSecondFactor,
    #[error("this Weaveling instance is not told where it is served, so it cannot add keys")]
    KeysUnavailable,
    #[error("no key is being added; begin again")]
    NoKeyBeingAdded,
    #[error("no key is being asked for; begin again")]
    NoKeyBeingAsked,
    #[error("the browser's answer makes no key for this instance")]
    KeyRefused,
    #[error("this key is added to an account already")]
    KeyHeldAlready,
    #[error("this account holds no such key")]
    NoSuchKey,
    #[error("this is not the account's password")]
    PasswordWrong,
    #[error("too many tries; wait {wait} before trying again")]
    Throttled { wait: Duration },
    #[error(transparent)]
    Events(#[from] ServiceError<AccountError>),
    #[error(transparent)]
    Secrets(#[from] SecretsError),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Projects(#[from] ProjectsError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error(transparent)]
    Throttles(#[from] ThrottlesError),
    #[error(transparent)]
    Unsent(#[from] Unsent),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for AccountsError {
    fn lost_race(&self) -> bool {
        matches!(self, AccountsError::Events(failure) if failure.lost_race())
    }
}
