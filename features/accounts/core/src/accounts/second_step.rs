use eventsourcing::AggregateId;
use serde_json::Value;
use transactions::Transaction;

use super::{AccountsCore, SignedIn};
use crate::account::{Account, AccountCommand};
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::key::{KeyId, KeyRole};
use crate::key_ceremonies::CeremonyFailed;
use crate::recovery_code::RecoveryCode;
use crate::second_factor::{PreferredWay, SecondStepWay};
use crate::secrets::{CeremonyKind, KeyCredential};
use crate::session::{SessionToken, Stage};
use crate::throttle::Guarded;
use crate::totp::{TotpSecret, TotpStep};
use crate::totp_key::TotpKey;

impl AccountsCore {
    /// Answers the second step a session owes with a code from the authenticator app.
    /// A fully signed-in session opens in its place.
    pub async fn answer_with_totp(
        &self,
        token: &SessionToken,
        code: &str,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        let account = self.owing(token).await?;
        let key = self.totp_key()?;
        let who = account.to_string();
        self.assert_admitted(Guarded::CheckingSecondFactor, &who)
            .await?;
        let (secret, last_accepted) = self.totp_secret_of(key, &account).await?;
        let step = self.accepted_step(&secret, code, Some(last_accepted))?;

        let answered = transactions::retrying!(&*self.transactions, |transaction| {
            if !self
                .second_factors
                .accept_step(transaction, &account, step)
                .await?
            {
                return Err(AccountsError::TotpCodeWrong);
            }
            self.second_factors
                .note_answered_by(transaction, &account, SecondStepWay::Totp)
                .await?;

            self.sign_in_after(transaction, token, &account).await
        })?;
        self.throttles
            .clear(Guarded::CheckingSecondFactor.as_str(), &who)
            .await?;

        Ok(answered)
    }

    /// The account's authenticator app secret, unsealed, and the last time step it accepted.
    /// It refuses as a wrong code where there is none, so the answer tells nothing more.
    async fn totp_secret_of(
        &self,
        key: &TotpKey,
        account: &AccountId,
    ) -> Result<(TotpSecret, TotpStep), AccountsError> {
        let kept = self
            .second_factors
            .totp_of(account)
            .await?
            .ok_or(AccountsError::TotpCodeWrong)?;
        let secret = key
            .unseal(&kept.secret, account)
            .ok_or(AccountsError::TotpCodeWrong)?;

        Ok((secret, kept.last_accepted))
    }

    /// Answers the second step a session owes with one of the account's recovery codes.
    /// That code can be used only this once.
    pub async fn answer_with_recovery_code(
        &self,
        token: &SessionToken,
        typed: &str,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        let account = self.owing(token).await?;
        let who = account.to_string();
        self.assert_admitted(Guarded::CheckingSecondFactor, &who)
            .await?;
        let Some(presented) = RecoveryCode::presented(typed) else {
            return Err(AccountsError::RecoveryCodeWrong);
        };
        let kept = self.second_factors.recovery_codes_of(&account).await?;
        let Some(hash) = presented.admitted_by(kept).await else {
            return Err(AccountsError::RecoveryCodeWrong);
        };

        let answered = transactions::retrying!(&*self.transactions, |transaction| {
            if !self
                .second_factors
                .use_recovery_code(transaction, &account, &hash)
                .await?
            {
                return Err(AccountsError::RecoveryCodeWrong);
            }
            self.carry_out_in(
                transaction,
                &account,
                None,
                AccountCommand::UseRecoveryCode,
                &account.acting(),
            )
            .await?;

            self.sign_in_after(transaction, token, &account).await
        })?;
        self.throttles
            .clear(Guarded::CheckingSecondFactor.as_str(), &who)
            .await?;

        Ok(answered)
    }

    /// Returns what the browser is asked, to get a touch of one of the keys that answer the account's second step.
    /// It replaces what was asked before for the same account, so only the latest ask can be answered.
    pub async fn begin_answering_with_key(
        &self,
        token: &SessionToken,
    ) -> Result<Value, AccountsError> {
        let account = self.owing(token).await?;
        let ceremonies = self.key_ceremonies()?;
        let held = self.second_step_credentials(&account).await?;
        self.assert_some_key_answers(&held)?;

        let (asked, held_back) = ceremonies
            .begin_answering(&held)
            .map_err(|_| AccountsError::KeyRefused)?;
        let begun_at = self.clock.now();
        let owing = token.digest();
        transactions::retrying!(&*self.transactions, |transaction| {
            self.ceremonies_under_way
                .hold_ceremony(
                    transaction,
                    &account,
                    CeremonyKind::Answering,
                    Some(&owing),
                    &held_back.0,
                    begun_at,
                )
                .await?;

            Ok::<_, AccountsError>(())
        })?;

        Ok(asked)
    }

    /// Answers the second step a session owes with a touch of a key.
    /// A fully signed-in session opens in its place.
    /// A touch cannot be guessed, so it is not blocked by wrong codes tried before.
    /// Those wrong codes may come from someone else who knows the password.
    pub async fn answer_with_key(
        &self,
        token: &SessionToken,
        answer: &Value,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        let account = self.owing(token).await?;
        let ceremonies = self.key_ceremonies()?;
        let who = account.to_string();
        let held = self.second_step_credentials(&account).await?;
        let asked = self
            .ceremony_in_time(&account, CeremonyKind::Answering, Some(&token.digest()))
            .await?
            .ok_or(AccountsError::NoKeyBeingAsked)?;
        let (key, renewed) =
            ceremonies
                .finish_answering(&asked, answer, &held)
                .map_err(|failed| match failed {
                    CeremonyFailed::NothingUnderWay => AccountsError::NoKeyBeingAsked,
                    CeremonyFailed::Refused => AccountsError::KeyRefused,
                })?;

        let answered = transactions::retrying!(&*self.transactions, |transaction| {
            if !self
                .key_credentials
                .renew_credential(transaction, &account, &key, &renewed)
                .await?
            {
                return Err(AccountsError::KeyRefused);
            }
            self.second_factors
                .note_answered_by(transaction, &account, SecondStepWay::Key)
                .await?;

            self.sign_in_after(transaction, token, &account).await
        })?;
        self.throttles
            .clear(Guarded::CheckingSecondFactor.as_str(), &who)
            .await?;

        Ok(answered)
    }

    /// The credentials of the account's keys that answer its second step.
    /// Passkeys that sign in alone are left out.
    async fn second_step_credentials(
        &self,
        account: &AccountId,
    ) -> Result<Vec<(KeyId, KeyCredential)>, AccountsError> {
        let holder = self.get(None, account).await?.state;

        Ok(self
            .key_credentials
            .credentials_of(account)
            .await?
            .into_iter()
            .filter(|(key, _)| {
                holder
                    .keys()
                    .get(key)
                    .is_some_and(|held| held.role == KeyRole::SecondFactor)
            })
            .collect())
    }

    /// Refuses where no key answers the account's second step.
    fn assert_some_key_answers(
        &self,
        held: &[(KeyId, KeyCredential)],
    ) -> Result<(), AccountsError> {
        if held.is_empty() {
            return Err(AccountsError::NoSuchKey);
        }

        Ok(())
    }

    /// The way the account's second step is asked for first: the way it chose, or the way that answered last.
    pub async fn asked_way(
        &self,
        account: &AccountId,
        holder: &Account,
    ) -> Result<Option<SecondStepWay>, AccountsError> {
        if holder.second_factor().is_none() {
            return Ok(None);
        }

        Ok(holder.asked_way(self.second_factors.answered_last_by(account).await?))
    }

    pub async fn choose_preferred_way(
        &self,
        account: &AccountId,
        way: PreferredWay,
    ) -> Result<(), AccountsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.carry_out_in(
                transaction,
                account,
                None,
                AccountCommand::ChoosePreferredWay(way),
                &account.acting(),
            )
            .await
        })
    }

    async fn owing(&self, token: &SessionToken) -> Result<AccountId, AccountsError> {
        match self
            .signed_in(token)
            .await?
            .filter(|signed_in| signed_in.session.stage == Stage::SecondFactorOwed)
        {
            Some(signed_in) => Ok(signed_in.session.account),
            None => Err(AccountsError::NoSecondFactorOwed),
        }
    }

    async fn sign_in_after(
        &self,
        transaction: &mut Transaction,
        owing: &SessionToken,
        account: &AccountId,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        self.sessions.end(transaction, &owing.digest()).await?;
        let holder = self
            .events
            .latest(Some(&mut *transaction), &AggregateId::from(account))
            .await?
            .state;

        let stage = holder.signs_in_to();

        self.open_session_within(transaction, *account, holder, stage, self.clock.now())
            .await
    }
}
