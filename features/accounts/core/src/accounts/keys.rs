use std::collections::BTreeMap;

use eventsourcing::{ServiceError, Version};
use serde_json::Value;
use transactions::Transaction;

use super::AccountsCore;
use crate::account::{Account, AccountCommand, AccountError};
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::key::{Key, KeyId, KeyName, KeyRole};
use crate::key_ceremonies::{AskedInCeremony, CeremonyFailed, KeyCeremonies};
use crate::recovery_code::RecoveryCode;
use crate::secrets::{CeremonyKind, KeyCredential};
use crate::session::{SessionToken, Stage, TokenDigest};
use crate::throttle::Guarded;

/// A key that was just added.
/// It holds the key's id, and the new session that replaces the one that added it.
/// It also holds the recovery codes, if the key is the account's first second factor.
#[derive(Debug)]
pub struct AddedKey {
    pub key: KeyId,
    pub session: SessionToken,
    pub recovery_codes: Option<Vec<RecoveryCode>>,
}

/// A passkey the browser just made, to take the place of a key the account holds.
struct Replacement {
    replaced: KeyId,
    key: KeyId,
    name: KeyName,
    role: KeyRole,
    credential: KeyCredential,
}

impl AccountsCore {
    pub fn holding_key_ceremonies(self, ceremonies: KeyCeremonies) -> Self {
        Self {
            key_ceremonies: Some(ceremonies),
            ..self
        }
    }

    pub fn keeps_keys(&self) -> bool {
        self.key_ceremonies.is_some()
    }

    pub async fn keys_of(
        &self,
        account: &AccountId,
    ) -> Result<BTreeMap<KeyId, Key>, AccountsError> {
        Ok(self.get(None, account).await?.state.keys().clone())
    }

    /// Returns what the browser is asked, to make a key in the given role.
    /// The role is either a passkey that signs in alone, or a key that answers the second step.
    /// It needs the account's password, because an added key is a way to sign in.
    pub async fn begin_adding_key(
        &self,
        account: &AccountId,
        role: KeyRole,
        replacing: Option<&KeyId>,
        password: &str,
    ) -> Result<Value, AccountsError> {
        let ceremonies = self.key_ceremonies()?;
        self.assert_password_fits(account, password).await?;
        let holder = self.get(None, account).await?.state;
        let held: Vec<_> = self
            .key_credentials
            .credentials_of(account)
            .await?
            .into_iter()
            .filter(|(key, _)| Some(key) != replacing)
            .map(|(_, credential)| credential)
            .collect();

        let (asked, held_back) = ceremonies.begin_adding(
            account,
            role,
            holder.email().as_str(),
            holder.name().as_str(),
            &held,
        );
        let begun_at = self.clock.now();
        transactions::retrying!(&*self.transactions, |transaction| {
            self.ceremonies_under_way
                .hold_ceremony(
                    transaction,
                    account,
                    CeremonyKind::Adding,
                    None,
                    &held_back.0,
                    begun_at,
                )
                .await?;

            Ok::<_, AccountsError>(())
        })?;

        Ok(asked)
    }

    /// Adds the key the browser made, under the given name.
    /// Every other session ends, and this session is replaced by a new one.
    pub async fn finish_adding_key(
        &self,
        account: &AccountId,
        name: &str,
        answer: &Value,
        session: &SessionToken,
    ) -> Result<AddedKey, AccountsError> {
        let ceremonies = self.key_ceremonies()?;
        let name = KeyName::new(name).map_err(AccountsError::InvalidKeyName)?;
        self.assert_key_name_free(account, &name).await?;
        let (role, credential) = self.made_key(ceremonies, account, answer).await?;
        let key = KeyId::generate(self.clock.now());
        let (codes, hashes) = RecoveryCode::drawn_and_hashed().await;

        let (first, token) = transactions::retrying!(&*self.transactions, |transaction| {
            let standing = self.get(Some(&mut *transaction), account).await?;
            let first = role == KeyRole::SecondFactor && standing.state.second_factor().is_none();
            self.keep_new_credential(transaction, account, &key, &credential)
                .await?;
            self.carry_out_in(
                transaction,
                account,
                Some(standing.version),
                AccountCommand::AddKey {
                    key,
                    name: name.clone(),
                    role,
                },
                &account.acting(),
            )
            .await?;
            if first {
                self.second_factors
                    .keep_recovery_codes(transaction, account, &hashes)
                    .await?;
            }
            let token = self
                .renew_session_within(transaction, account, standing.state, session)
                .await?;

            Ok::<_, AccountsError>((first, token))
        })?;
        self.check_sessions();

        Ok(AddedKey {
            key,
            session: token,
            recovery_codes: first.then_some(codes),
        })
    }

    pub async fn rename_key(
        &self,
        account: &AccountId,
        key: &KeyId,
        name: &str,
    ) -> Result<(), AccountsError> {
        let name = KeyName::new(name).map_err(AccountsError::InvalidKeyName)?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.carry_out_in(
                transaction,
                account,
                None,
                AccountCommand::RenameKey {
                    key: *key,
                    name: name.clone(),
                },
                &account.acting(),
            )
            .await
        })
    }

    /// Removes a key, which needs the account's password.
    /// Every other session ends, and this session is replaced by a new one.
    pub async fn remove_key(
        &self,
        account: &AccountId,
        key: &KeyId,
        password: &str,
        session: &SessionToken,
    ) -> Result<SessionToken, AccountsError> {
        self.assert_password_fits(account, password).await?;

        let token = transactions::retrying!(&*self.transactions, |transaction| {
            let standing = self.get(Some(&mut *transaction), account).await?;
            self.assert_holds_key(&standing.state, key)?;
            self.key_credentials
                .forget_credential(transaction, account, key)
                .await?;
            self.forget_recovery_codes_with_last_factor(transaction, account, &standing.state, key)
                .await?;
            self.carry_out_in(
                transaction,
                account,
                Some(standing.version),
                AccountCommand::RemoveKey { key: *key },
                &account.acting(),
            )
            .await?;

            self.renew_session_within(transaction, account, standing.state, session)
                .await
        })?;
        self.check_sessions();

        Ok(token)
    }

    /// Replaces a key of the account with the passkey the browser just made, keeping the key's name.
    /// It needs the account's password.
    /// This is how a key that answers the second step becomes a passkey: it is made again as a passkey.
    /// If the old key was the last second factor, the second step ends, and its recovery codes are deleted.
    pub async fn replace_key_by_passkey(
        &self,
        account: &AccountId,
        replaced: &KeyId,
        answer: &Value,
        password: &str,
        session: &SessionToken,
    ) -> Result<AddedKey, AccountsError> {
        let ceremonies = self.key_ceremonies()?;
        self.assert_password_fits(account, password).await?;
        let replacement = self
            .passkey_replacing(ceremonies, account, replaced, answer)
            .await?;

        let token = transactions::retrying!(&*self.transactions, |transaction| {
            let standing = self.get(Some(&mut *transaction), account).await?;
            self.assert_holds_key(&standing.state, replaced)?;
            self.replace_credential(transaction, account, &replacement)
                .await?;
            self.forget_recovery_codes_with_last_factor(
                transaction,
                account,
                &standing.state,
                replaced,
            )
            .await?;
            self.replace_key_within(transaction, account, standing.version, &replacement)
                .await?;

            self.renew_session_within(transaction, account, standing.state, session)
                .await
        })?;
        self.check_sessions();

        Ok(AddedKey {
            key: replacement.key,
            session: token,
            recovery_codes: None,
        })
    }

    /// Lets a passkey answer the second step, instead of signing in alone.
    /// It needs the account's password.
    /// Any passkey is able to answer the second step.
    /// If it becomes the account's first second factor, new recovery codes are created.
    /// Every other session ends.
    pub async fn demote_key(
        &self,
        account: &AccountId,
        key: &KeyId,
        password: &str,
        session: &SessionToken,
    ) -> Result<AddedKey, AccountsError> {
        self.assert_password_fits(account, password).await?;
        let (codes, hashes) = RecoveryCode::drawn_and_hashed().await;

        let (first, token) = transactions::retrying!(&*self.transactions, |transaction| {
            let standing = self.get(Some(&mut *transaction), account).await?;
            let Some(held) = standing.state.keys().get(key) else {
                return Err(AccountsError::NoSuchKey);
            };
            let first = held.role == KeyRole::Primary && standing.state.second_factor().is_none();
            self.carry_out_in(
                transaction,
                account,
                Some(standing.version),
                AccountCommand::DemoteKey { key: *key },
                &account.acting(),
            )
            .await?;
            if first {
                self.second_factors
                    .keep_recovery_codes(transaction, account, &hashes)
                    .await?;
            }
            let token = self
                .renew_session_within(transaction, account, standing.state, session)
                .await?;

            Ok::<_, AccountsError>((first, token))
        })?;
        self.check_sessions();

        Ok(AddedKey {
            key: *key,
            session: token,
            recovery_codes: first.then_some(codes),
        })
    }

    /// The passkey the browser made to replace the given key, under that key's name.
    /// It refuses a key the account does not hold, and a key that does not sign in alone.
    async fn passkey_replacing(
        &self,
        ceremonies: &KeyCeremonies,
        account: &AccountId,
        replaced: &KeyId,
        answer: &Value,
    ) -> Result<Replacement, AccountsError> {
        let name = self.name_of_key(account, replaced).await?;
        let (role, credential) = self.made_key(ceremonies, account, answer).await?;
        self.assert_signs_in_alone(role)?;

        Ok(Replacement {
            replaced: *replaced,
            key: KeyId::generate(self.clock.now()),
            name,
            role,
            credential,
        })
    }

    /// The name of a key the account holds. It refuses a key the account does not hold.
    async fn name_of_key(
        &self,
        account: &AccountId,
        key: &KeyId,
    ) -> Result<KeyName, AccountsError> {
        match self.get(None, account).await?.state.keys().get(key) {
            Some(held) => Ok(held.name.clone()),
            None => Err(AccountsError::NoSuchKey),
        }
    }

    /// The role and credential of the key the browser made.
    /// The ceremony is taken out, so the answer counts only once.
    /// It refuses an answer when no key is being added, or when the answer does not fit.
    async fn made_key(
        &self,
        ceremonies: &KeyCeremonies,
        account: &AccountId,
        answer: &Value,
    ) -> Result<(KeyRole, KeyCredential), AccountsError> {
        let asked = self
            .ceremony_in_time(account, CeremonyKind::Adding, None)
            .await?
            .ok_or(AccountsError::NoKeyBeingAdded)?;

        ceremonies
            .finish_adding(&asked, answer)
            .map_err(|refused| match refused {
                CeremonyFailed::NothingUnderWay => AccountsError::NoKeyBeingAdded,
                CeremonyFailed::Refused => AccountsError::KeyRefused,
            })
    }

    /// Takes out the account's ceremony of that kind, if it began in time.
    /// One that ran out is taken out all the same, and not returned.
    pub(super) async fn ceremony_in_time(
        &self,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
    ) -> Result<Option<AskedInCeremony>, AccountsError> {
        let now = self.clock.now();

        let taken = transactions::retrying!(&*self.transactions, |transaction| {
            Ok::<_, AccountsError>(
                self.ceremonies_under_way
                    .take_ceremony(transaction, account, kind, owing)
                    .await?,
            )
        })?;

        Ok(taken
            .filter(|(_, begun_at)| now - *begun_at < KeyCeremonies::LASTS)
            .map(|(written, _)| AskedInCeremony(written)))
    }

    /// Keeps the credential of a new key. It refuses a credential that a key holds already.
    async fn keep_new_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
        credential: &KeyCredential,
    ) -> Result<(), AccountsError> {
        if !self
            .key_credentials
            .keep_credential(transaction, account, key, credential)
            .await?
        {
            return Err(AccountsError::KeyHeldAlready);
        }

        Ok(())
    }

    /// Forgets the replaced key's credential and keeps the new passkey's in its place.
    async fn replace_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        replacement: &Replacement,
    ) -> Result<(), AccountsError> {
        self.key_credentials
            .forget_credential(transaction, account, &replacement.replaced)
            .await?;

        self.keep_new_credential(
            transaction,
            account,
            &replacement.key,
            &replacement.credential,
        )
        .await
    }

    /// Forgets the account's recovery codes when the given key is its last second factor.
    async fn forget_recovery_codes_with_last_factor(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        holder: &Account,
        key: &KeyId,
    ) -> Result<(), AccountsError> {
        if holder.answers_second_step_without_key(key) {
            return Ok(());
        }
        self.second_factors
            .forget_recovery_codes(transaction, account)
            .await?;

        Ok(())
    }

    /// Removes the replaced key from the account, and adds the new passkey under its name.
    async fn replace_key_within(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        replacement: &Replacement,
    ) -> Result<(), AccountsError> {
        self.carry_out_in(
            transaction,
            account,
            Some(version),
            AccountCommand::RemoveKey {
                key: replacement.replaced,
            },
            &account.acting(),
        )
        .await?;

        self.carry_out_in(
            transaction,
            account,
            None,
            AccountCommand::AddKey {
                key: replacement.key,
                name: replacement.name.clone(),
                role: replacement.role,
            },
            &account.acting(),
        )
        .await
    }

    /// Ends the given session and opens a new, signed-in one in its place.
    async fn renew_session_within(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        holder: Account,
        session: &SessionToken,
    ) -> Result<SessionToken, AccountsError> {
        self.sessions.end(transaction, &session.digest()).await?;
        let (token, _) = self
            .open_session_within(
                transaction,
                *account,
                holder,
                Stage::SignedIn,
                self.clock.now(),
            )
            .await?;

        Ok(token)
    }

    /// Refuses a password that does not belong to the account.
    /// Tries are throttled per account, the same way as when signing in.
    pub(super) async fn assert_password_fits(
        &self,
        account: &AccountId,
        password: &str,
    ) -> Result<(), AccountsError> {
        let who = account.to_string();
        self.assert_admitted(Guarded::ConfirmingPassword, &who)
            .await?;
        let confirmed = match self.passwords.of(account).await? {
            Some(kept) => kept.admits_aside(password).await,
            None => false,
        };
        if !confirmed {
            return Err(AccountsError::PasswordWrong);
        }
        self.throttles
            .clear(Guarded::ConfirmingPassword.as_str(), &who)
            .await?;

        Ok(())
    }

    /// Refuses a name that another key of the account goes by already.
    async fn assert_key_name_free(
        &self,
        account: &AccountId,
        name: &KeyName,
    ) -> Result<(), AccountsError> {
        if self
            .get(None, account)
            .await?
            .state
            .keys()
            .values()
            .any(|held| held.name == *name)
        {
            return Err(AccountsError::Events(ServiceError::Refused(
                AccountError::KeyNameTaken,
            )));
        }

        Ok(())
    }

    /// Refuses a key the account does not hold.
    pub(super) fn assert_holds_key(
        &self,
        holder: &Account,
        key: &KeyId,
    ) -> Result<(), AccountsError> {
        if !holder.keys().contains_key(key) {
            return Err(AccountsError::NoSuchKey);
        }

        Ok(())
    }

    /// Refuses a key made to answer the second step, where a passkey that signs in alone is asked for.
    fn assert_signs_in_alone(&self, role: KeyRole) -> Result<(), AccountsError> {
        if role != KeyRole::Primary {
            return Err(AccountsError::KeyRefused);
        }

        Ok(())
    }

    pub(super) fn key_ceremonies(&self) -> Result<&KeyCeremonies, AccountsError> {
        self.key_ceremonies
            .as_ref()
            .ok_or(AccountsError::KeysUnavailable)
    }
}
