use std::error::Error;
use std::sync::Arc;
use transacting::Transaction;

use async_trait::async_trait;
use thiserror::Error;
use time::OffsetDateTime;

use crate::code::{CodeDigest, CodePurpose, PendingVerification};
use crate::id::AccountId;
use crate::key::KeyId;
use crate::password::PasswordHash;
use crate::recovery_code::RecoveryCodeHash;
use crate::second_factor::SecondStepWay;
use crate::session::{Session, TokenDigest};
use crate::ticket::InvitationTicket;
use crate::totp::TotpStep;
use crate::totp_key::SealedTotpSecret;
use email::EmailAddress;
use throttling::Throttles;

#[derive(Debug, Error)]
pub enum SecretsError {
    #[error("this address already belongs to an account")]
    Taken,
    #[error(transparent)]
    Backend(Box<dyn Error + Send + Sync>),
}

impl SecretsError {
    /// The secrets' backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

#[derive(Clone)]
pub struct SecretStores {
    pub email_addresses: Arc<dyn EmailAddresses>,
    pub passwords: Arc<dyn Passwords>,
    pub verifications: Arc<dyn Verifications>,
    pub sessions: Arc<dyn Sessions>,
    pub throttles: Arc<dyn Throttles>,
    pub operators: Arc<dyn Operators>,
    pub invitation_tickets: Arc<dyn InvitationTickets>,
    pub second_factors: Arc<dyn SecondFactors>,
    pub key_credentials: Arc<dyn KeyCredentials>,
    pub key_ceremonies: Arc<dyn KeyCeremoniesUnderWay>,
}

impl SecretStores {
    pub fn kept_by<S>(secrets: Arc<S>, throttles: Arc<dyn Throttles>) -> Self
    where
        S: EmailAddresses
            + Passwords
            + Verifications
            + Sessions
            + Operators
            + InvitationTickets
            + SecondFactors
            + KeyCredentials
            + KeyCeremoniesUnderWay
            + 'static,
    {
        Self {
            email_addresses: secrets.clone(),
            passwords: secrets.clone(),
            verifications: secrets.clone(),
            sessions: secrets.clone(),
            throttles,
            operators: secrets.clone(),
            invitation_tickets: secrets.clone(),
            second_factors: secrets.clone(),
            key_credentials: secrets.clone(),
            key_ceremonies: secrets,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attempt {
    Nothing,
    Exhausted,
    Counted(PendingVerification),
}

/// Personal data: each account's email address, and when it was claimed.
/// Kept so that an address belongs to one account only, and to sign in by it.
/// Cleaned up: `sweep-deleted-accounts` releases the address once the account is deleted.
#[async_trait]
pub trait EmailAddresses: Send + Sync {
    async fn claim(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), SecretsError>;

    async fn take_over(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        from: &AccountId,
        to: &AccountId,
        claimed_before: OffsetDateTime,
        at: OffsetDateTime,
    ) -> Result<bool, SecretsError>;

    async fn holder(
        &self,
        within: Option<&mut Transaction>,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, SecretsError>;

    async fn release(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        account: &AccountId,
    ) -> Result<(), SecretsError>;
}

/// Personal data: the hash of each account's password, never the password itself.
/// Kept so that the account's holder can sign in.
/// Cleaned up: `sweep-deleted-accounts` forgets the hash once the account is deleted.
#[async_trait]
pub trait Passwords: Send + Sync {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        password: &PasswordHash,
    ) -> Result<(), SecretsError>;

    async fn of(&self, account: &AccountId) -> Result<Option<PasswordHash>, SecretsError>;
    /// Forgets the account's password, for good.
    async fn forget_password_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError>;
}

/// Personal data: which account a session is for, its stage, and when it began and ends.
/// The token is kept as a digest only.
/// Kept so that a signed-in browser stays signed in.
/// Cleaned up: a session signed in runs out after seven days unused, and thirty days after
/// it began at the latest. Signing out ends a session at once.
/// `forget-run-out-sessions-and-codes` forgets a session a day after it runs out.
/// `sweep-deleted-accounts` ends every session of a deleted account.
/// Beginning a session ends the account's oldest beyond `SESSIONS_PER_ACCOUNT`, or beyond
/// `SESSIONS_OWING_PER_ACCOUNT` among those owing a second factor.
#[async_trait]
pub trait Sessions: Send + Sync {
    async fn open(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        session: &Session,
    ) -> Result<(), SecretsError>;

    async fn find(&self, digest: &TokenDigest) -> Result<Option<Session>, SecretsError>;

    /// Moves when the session runs out to a later time; an earlier one leaves it as it is.
    async fn extend(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        until: OffsetDateTime,
    ) -> Result<(), SecretsError>;

    async fn end(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<(), SecretsError>;
    /// Ends every session of the account, at whatever stage.
    async fn end_every_session_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError>;
    /// Ends the account's oldest sessions, by when they began, so that no more than so many are left.
    /// With `owing` it looks only at the sessions that owe a second factor, and without it only at
    /// the others.
    async fn keep_newest_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        owing: bool,
        keep: usize,
    ) -> Result<(), SecretsError>;
    /// Forgets at most `at_most` sessions that expired before the given time, oldest first.
    /// Returns how many were forgotten.
    async fn forget_sessions_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError>;
}

/// Personal data: which account a code was sent to, and how often it was tried.
/// The code is kept as a digest only.
/// Kept so that a code can be checked, and its tries counted.
/// Cleaned up: a code is forgotten once it is used.
/// `forget-run-out-sessions-and-codes` forgets a code a day after it runs out.
/// `sweep-deleted-accounts` forgets every code of a deleted account.
#[async_trait]
pub trait Verifications: Send + Sync {
    async fn issue(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        pending: &PendingVerification,
    ) -> Result<(), SecretsError>;

    async fn attempt(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        within: u32,
    ) -> Result<Attempt, SecretsError>;

    async fn close(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        digest: &CodeDigest,
    ) -> Result<bool, SecretsError>;
    /// Forgets every code issued to the account, for whatever purpose.
    async fn forget_codes_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError>;
    /// Forgets at most `at_most` codes that expired before the given time, oldest first.
    /// Returns how many were forgotten.
    async fn forget_codes_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError>;
}

/// Personal data: which accounts operate this Weaveling instance.
/// The first operator's code is kept too, as a digest, with the account it is held for.
/// Kept so that operators keep their role, and the first one can claim it.
/// Cleaned up: an account stops being an operator when it asks to be deleted.
/// The code is forgotten once the first operator takes it.
#[async_trait]
pub trait Operators: Send + Sync {
    async fn keep_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<bool, SecretsError>;

    async fn holds_code(&self, digest: &TokenDigest) -> Result<bool, SecretsError>;

    /// Reserves the code for the first account that signs up with it, so nobody else can sign up with it.
    /// Returns false if the code is not stored, or if it is already reserved for another account.
    async fn hold_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        account: &AccountId,
    ) -> Result<bool, SecretsError>;

    /// Takes the code, once, for the account that becomes the operator.
    /// This only works if the code is not reserved for another account.
    async fn take_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        account: &AccountId,
    ) -> Result<bool, SecretsError>;

    async fn appoint(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError>;

    async fn dismiss(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Dismissal, SecretsError>;

    async fn is_appointed(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<bool, SecretsError>;

    async fn any_appointed(&self) -> Result<bool, SecretsError>;
}

/// Personal data: the address each invitation went to.
/// The link's token is kept as a digest only.
/// Kept so that someone can sign up with the invitation's link.
/// Cleaned up: `keep-invitation-tickets` hears how each invitation ends.
/// A withdrawn or declined invitation's ticket can no longer be used.
/// Its address stays until the invitation is retired.
/// Then the listener erases the ticket's address, digest and time, and keeps only a tombstone,
/// so an issue heard late keeps no ticket again. `forget-old-account-tombstones` forgets the tombstone later.
#[async_trait]
pub trait InvitationTickets: Send + Sync {
    async fn keep_ticket(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        ticket: &InvitationTicket,
    ) -> Result<bool, SecretsError>;

    async fn find_ticket(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<InvitationTicket>, SecretsError>;

    async fn take_ticket(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<Option<InvitationTicket>, SecretsError>;

    async fn digest_of_ticket(&self, invitation: &str)
    -> Result<Option<TokenDigest>, SecretsError>;

    async fn forget_ticket(
        &self,
        transaction: &mut Transaction,
        invitation: &str,
    ) -> Result<(), SecretsError>;

    /// Retired again, it keeps the time it was first retired at.
    async fn retire_ticket(
        &self,
        transaction: &mut Transaction,
        invitation: &str,
        at: OffsetDateTime,
    ) -> Result<(), SecretsError>;

    /// Forgets the oldest tombstones first, and no more than asked; it answers how many.
    async fn forget_tombstones_of_tickets_retired_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError>;
}

/// TOTP as it is kept: its sealed secret, and the step of the last code it accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptTotp {
    pub secret: SealedTotpSecret,
    pub last_accepted: TotpStep,
}

/// An account's second-factor secrets.
///
/// A TOTP secret being set up is kept until a code for it is confirmed.
/// Then it becomes the secret in use for signing in.
/// Setting up TOTP again leaves the old secret in use until the new setup is finished.
/// The account's recovery codes are stored too, as hashes.
/// Personal data: each account's TOTP secrets, sealed, and the step it last accepted.
/// It also keeps the account's recovery codes as hashes.
/// And it keeps the way that answered the account's second step last.
/// Kept so that the account's holder can pass the second step of signing in.
/// Cleaned up: removing TOTP forgets its secrets.
/// `sweep-deleted-accounts` forgets all of it once the account is deleted.
#[async_trait]
pub trait SecondFactors: Send + Sync {
    async fn begin_setting_up(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        secret: &SealedTotpSecret,
    ) -> Result<(), SecretsError>;

    async fn totp_being_set_up(
        &self,
        account: &AccountId,
    ) -> Result<Option<SealedTotpSecret>, SecretsError>;

    async fn finish_setting_up(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        being_set_up: &SealedTotpSecret,
        accepted: TotpStep,
    ) -> Result<bool, SecretsError>;

    async fn totp_of(&self, account: &AccountId) -> Result<Option<KeptTotp>, SecretsError>;

    async fn accept_step(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        step: TotpStep,
    ) -> Result<bool, SecretsError>;

    async fn keep_recovery_codes(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        codes: &[RecoveryCodeHash],
    ) -> Result<(), SecretsError>;

    async fn recovery_codes_of(
        &self,
        account: &AccountId,
    ) -> Result<Vec<RecoveryCodeHash>, SecretsError>;

    async fn use_recovery_code(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        code: &RecoveryCodeHash,
    ) -> Result<bool, SecretsError>;

    /// Forgets the account's TOTP: the one in use and any being set up.
    /// Its recovery codes stay, because they belong to the second step as a whole.
    async fn forget_totp(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError>;

    async fn forget_recovery_codes(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError>;

    /// Records the way that answered the account's second step, replacing the one recorded before.
    async fn note_answered_by(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        way: SecondStepWay,
    ) -> Result<(), SecretsError>;

    async fn answered_last_by(
        &self,
        account: &AccountId,
    ) -> Result<Option<SecondStepWay>, SecretsError>;
    /// Forgets the account's whole second step.
    /// That is the TOTP in use and any being set up, the recovery codes, and the way that answered last.
    async fn forget_second_factors_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dismissal {
    Dismissed,
    LastOne,
    NotAppointed,
}

/// A key's credential as webauthn-rs wrote it, stored whole and not read here.
/// It contains the public key, the counter, and what the key can do.
/// Its id comes from the browser, so all accounts share one space of ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyCredential {
    pub id: Vec<u8>,
    pub written: String,
}

/// The credentials of every account's keys, one per key.
/// The kind of a key ceremony an account has under way. It holds at most one of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CeremonyKind {
    /// A key or passkey being made.
    Adding,
    /// A touch of a key asked for, to answer the second step.
    Answering,
}

impl CeremonyKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Adding => "adding",
            Self::Answering => "answering",
        }
    }
}

/// Personal data: what was asked in a key ceremony an account has under way, and when it began.
/// Also the digests of the sign-ins by passkey that were used, and when they began.
/// Kept so that the browser's answer can be checked on whichever instance it reaches,
/// and so that a sign-in by passkey counts only once.
/// Cleaned up: a ceremony is taken out once it is answered, and one begun again replaces the one before.
/// `forget-run-out-sessions-and-codes` forgets what began a day ago or more.
/// `sweep-deleted-accounts` leaves them, as they are forgotten within a day all the same.
#[async_trait]
pub trait KeyCeremoniesUnderWay: Send + Sync {
    /// Holds a ceremony that has begun for the account, replacing an earlier one of the same kind.
    /// `owing` names the session that alone may finish it, if only one may.
    async fn hold_ceremony(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
        written: &str,
        begun_at: OffsetDateTime,
    ) -> Result<(), SecretsError>;

    /// Takes out the account's ceremony of that kind, so it can be finished only once.
    /// Returns what was asked and when it began.
    /// A ceremony held for another session than `owing` stays held, and nothing is returned.
    async fn take_ceremony(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
    ) -> Result<Option<(String, OffsetDateTime)>, SecretsError>;

    /// Whether the sign-in by passkey was used already.
    async fn sign_in_used(&self, sign_in: &TokenDigest) -> Result<bool, SecretsError>;

    /// Notes that the sign-in by passkey was used.
    /// Returns false if it was used before.
    async fn first_use_of_sign_in(
        &self,
        transaction: &mut Transaction,
        sign_in: &TokenDigest,
        begun_at: OffsetDateTime,
    ) -> Result<bool, SecretsError>;

    /// Forgets at most `at_most` ceremonies, and at most `at_most` used sign-ins, begun before the given time, oldest first.
    /// Returns how many were forgotten.
    async fn forget_ceremonies_begun_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError>;
}

/// Each credential belongs to exactly one key of one account.
/// Personal data: each key's credential, with its public key and counter.
/// Kept so that the account's holder can sign in with the key.
/// Cleaned up: removing a key forgets its credential.
/// `sweep-deleted-accounts` forgets every credential once the account is deleted.
#[async_trait]
pub trait KeyCredentials: Send + Sync {
    /// Stores a new key's credential.
    /// Returns false if a key of any account already holds a credential with that id.
    async fn keep_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
        credential: &KeyCredential,
    ) -> Result<bool, SecretsError>;

    /// An account's credentials, the oldest key first.
    async fn credentials_of(
        &self,
        account: &AccountId,
    ) -> Result<Vec<(KeyId, KeyCredential)>, SecretsError>;

    /// Overwrites a key's credential with its state after a use.
    /// Returns false if the key has no credential.
    async fn renew_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
        written: &str,
    ) -> Result<bool, SecretsError>;

    async fn forget_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
    ) -> Result<(), SecretsError>;
    /// Forgets the credentials of every key of the account.
    async fn forget_credentials_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError>;
}
