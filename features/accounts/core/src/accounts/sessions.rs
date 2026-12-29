use limits::Limit;
use socket_ends::SessionEnd;
use time::OffsetDateTime;
use tokio::sync::watch;
use transactions::Transaction;

use super::AccountsCore;
use crate::account::Account;
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::password::PasswordHash;
use crate::session::{Session, SessionToken, Stage, TokenDigest};
use crate::session_end;
use crate::throttle::Guarded;
use email::EmailAddress;

/// The sessions one account keeps past the second factor; beginning another ends the oldest.
pub const SESSIONS_PER_ACCOUNT: Limit = Limit::of("sessions of one account", 50);

/// The sessions one account keeps that still owe a second factor; beginning another ends the
/// oldest of them. They are counted apart, so that whoever knows only the password cannot end
/// the sessions of the account's owner.
pub const SESSIONS_OWING_PER_ACCOUNT: Limit =
    Limit::of("sessions of one account owing a second factor", 10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    pub session: Session,
    pub account: Account,
}

impl AccountsCore {
    pub async fn sign_in(&self, email: &str, password: &str) -> Result<AccountId, AccountsError> {
        Ok(self.signed_in_as(email, password).await?.0)
    }

    async fn signed_in_as(
        &self,
        email: &str,
        password: &str,
    ) -> Result<(AccountId, Account, OffsetDateTime), AccountsError> {
        let email = EmailAddress::new(email)?;
        self.assert_admitted(Guarded::SigningIn, email.as_str())
            .await?;
        let began = self.clock.now();

        let Some((id, account, kept)) = self.signing_in_as(&email).await? else {
            let _same_work = PasswordHash::stand_in().admits_aside(password).await;
            return Err(AccountsError::SignInRefused);
        };
        if !kept.admits_aside(password).await {
            return Err(AccountsError::SignInRefused);
        }
        self.throttles
            .clear(Guarded::SigningIn.as_str(), email.as_str())
            .await?;
        self.assert_may_sign_in(&account)?;

        Ok((id, account, began))
    }

    /// Refuses an account its operator locked, and one whose address is not confirmed yet.
    pub(super) fn assert_may_sign_in(&self, account: &Account) -> Result<(), AccountsError> {
        if account.is_locked_by_the_operator() {
            return Err(AccountsError::Locked);
        }
        self.assert_verified(account)
    }

    /// Refuses an account whose address is not confirmed yet.
    pub(super) fn assert_verified(&self, account: &Account) -> Result<(), AccountsError> {
        if !account.is_verified() {
            return Err(AccountsError::NotVerifiedYet);
        }

        Ok(())
    }

    pub async fn begin_session(
        &self,
        email: &str,
        password: &str,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        let (id, account, began) = self.signed_in_as(email, password).await?;
        let stage = match account.second_factor() {
            Some(_) => Stage::SecondFactorOwed,
            None => account.signs_in_to(),
        };

        transactions::retrying!(&*self.transactions, |transaction| {
            self.open_session_within(transaction, id, account.clone(), stage, began)
                .await
        })
    }

    pub(super) async fn open_session_within(
        &self,
        transaction: &mut Transaction,
        id: AccountId,
        account: Account,
        stage: Stage,
        began: OffsetDateTime,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        let token = SessionToken::drawn();
        let session = Session::begun(id, stage, began);
        self.sessions
            .open(transaction, &token.digest(), &session)
            .await?;
        let owing = stage == Stage::SecondFactorOwed;
        let keep = if owing {
            SESSIONS_OWING_PER_ACCOUNT
        } else {
            SESSIONS_PER_ACCOUNT
        };
        self.sessions
            .keep_newest_of(transaction, &id, owing, keep.most())
            .await?;

        Ok((token, SignedIn { session, account }))
    }

    /// Who the session the token holds is signed in as, while it runs. Using it so moves when it
    /// runs out to a week later, though no further than thirty days after it began.
    pub async fn signed_in(&self, token: &SessionToken) -> Result<Option<SignedIn>, AccountsError> {
        let Some(mut signed_in) = self.still_signed_in(token).await? else {
            return Ok(None);
        };
        if let Some(until) = signed_in.session.extended_by_use(self.clock.now()) {
            let digest = token.digest();
            transactions::retrying!(&*self.transactions, |transaction| {
                self.sessions.extend(transaction, &digest, until).await?;

                Ok::<_, AccountsError>(())
            })?;
            signed_in.session.until = until;
        }

        Ok(Some(signed_in))
    }

    /// Who the session the token holds is signed in as, while it runs, without counting as a use.
    async fn still_signed_in(
        &self,
        token: &SessionToken,
    ) -> Result<Option<SignedIn>, AccountsError> {
        let digest = token.digest();
        let Some(session) = self.sessions.find(&digest).await? else {
            return Ok(None);
        };
        if session.is_over(self.clock.now()) {
            self.end_session_by_digest(&digest).await?;
            return Ok(None);
        }
        let account = self.get(None, &session.account).await?.state;
        let gone_meanwhile =
            session.stage == Stage::SignedIn && account.pending_deletion().is_some();
        if account.is_locked_by_the_operator()
            || gone_meanwhile
            || !account.counts_session_begun(session.begun)
        {
            self.end_session_by_digest(&digest).await?;
            return Ok(None);
        }

        Ok(Some(SignedIn { session, account }))
    }

    pub async fn end_session(&self, token: &SessionToken) -> Result<(), AccountsError> {
        self.end_session_by_digest(&token.digest()).await?;
        self.check_sessions();

        Ok(())
    }

    async fn signing_in_as(
        &self,
        email: &EmailAddress,
    ) -> Result<Option<(AccountId, Account, PasswordHash)>, AccountsError> {
        let Some((id, account)) = self.whose(None, email).await? else {
            return Ok(None);
        };
        let Some(kept) = self.passwords.of(&id).await? else {
            return Ok(None);
        };

        Ok(Some((id, account, kept)))
    }

    pub fn session_end(&self, token: &SessionToken, until: OffsetDateTime) -> SessionEnd {
        session_end::of(self.clone(), SessionToken::sent_back(token.as_str()), until)
    }

    pub(crate) fn session_checks(&self) -> watch::Receiver<u64> {
        self.sessions_checked.subscribe()
    }

    pub(crate) fn now(&self) -> OffsetDateTime {
        self.clock.now()
    }

    pub(crate) async fn still_acting(&self, token: &SessionToken) -> bool {
        !matches!(self.still_signed_in(token).await, Ok(None))
    }

    /// When the session the token holds runs out as it stands; none once it ended or cannot be asked.
    pub(crate) async fn running_until(&self, token: &SessionToken) -> Option<OffsetDateTime> {
        match self.still_signed_in(token).await {
            Ok(Some(signed_in)) => Some(signed_in.session.until),
            Ok(None) | Err(_) => None,
        }
    }

    async fn end_session_by_digest(&self, digest: &TokenDigest) -> Result<(), AccountsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.sessions.end(transaction, digest).await?;

            Ok(())
        })
    }

    pub(super) fn check_sessions(&self) {
        self.sessions_checked.send_modify(|checked| *checked += 1);
    }
}
