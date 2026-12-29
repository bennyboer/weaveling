use serde_json::Value;

use super::{AccountsCore, SignedIn};
use crate::account::Account;
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::key::{KeyId, KeyRole};
use crate::key_ceremonies::{CeremonyFailed, SigningIn};
use crate::secrets::KeyCredential;
use crate::session::SessionToken;

impl AccountsCore {
    /// Starts a sign-in with any passkey the browser holds for this instance, before anybody is named.
    /// Returns the id of the sign-in, and what the browser is asked.
    pub fn begin_signing_in_with_passkey(&self) -> Result<(SigningIn, Value), AccountsError> {
        Ok(self.key_ceremonies()?.begin_signing_in(self.clock.now()))
    }

    /// Signs in with a passkey alone.
    /// The device has already checked who holds the passkey, so no second step is needed.
    pub async fn sign_in_with_passkey(
        &self,
        signing_in: &SigningIn,
        answer: &Value,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        let ceremonies = self.key_ceremonies()?;
        let (account, named) = ceremonies
            .named_by(answer)
            .map_err(|_| AccountsError::KeyRefused)?;
        let holder = self
            .get(None, &account)
            .await
            .map_err(|_| AccountsError::KeyRefused)?
            .state;
        let (key, credential) = self.passkey_named(&account, &holder, &named).await?;
        let sign_in = signing_in.digest();
        if self.ceremonies_under_way.sign_in_used(&sign_in).await? {
            return Err(AccountsError::NoKeyBeingAsked);
        }
        let (renewed, begun_at) = ceremonies
            .finish_signing_in(signing_in, answer, &credential, self.clock.now())
            .map_err(|failed| match failed {
                CeremonyFailed::NothingUnderWay => AccountsError::NoKeyBeingAsked,
                CeremonyFailed::Refused => AccountsError::KeyRefused,
            })?;
        let first_use = transactions::retrying!(&*self.transactions, |transaction| {
            Ok::<_, AccountsError>(
                self.ceremonies_under_way
                    .first_use_of_sign_in(transaction, &sign_in, begun_at)
                    .await?,
            )
        })?;
        if !first_use {
            return Err(AccountsError::NoKeyBeingAsked);
        }
        self.assert_may_sign_in(&holder)?;
        let began = self.clock.now();

        transactions::retrying!(&*self.transactions, |transaction| {
            if !self
                .key_credentials
                .renew_credential(transaction, &account, &key, &renewed)
                .await?
            {
                return Err(AccountsError::KeyRefused);
            }

            self.open_session_within(
                transaction,
                account,
                holder.clone(),
                holder.signs_in_to(),
                began,
            )
            .await
        })
    }

    /// The account's passkey that signs in alone and whose credential the browser named.
    async fn passkey_named(
        &self,
        account: &AccountId,
        holder: &Account,
        named: &[u8],
    ) -> Result<(KeyId, KeyCredential), AccountsError> {
        self.key_credentials
            .credentials_of(account)
            .await?
            .into_iter()
            .find(|(key, credential)| {
                credential.id == named
                    && holder
                        .keys()
                        .get(key)
                        .is_some_and(|held| held.role == KeyRole::Primary)
            })
            .ok_or(AccountsError::KeyRefused)
    }
}
