use std::collections::BTreeMap;

use accounts_core::{AccountId, KeyCredential, KeyCredentials, KeyId, SecretsError};
use async_trait::async_trait;
use transactions::Transaction;

use super::InMemorySecrets;

#[async_trait]
impl KeyCredentials for InMemorySecrets {
    async fn keep_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
        credential: &KeyCredential,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        let held = kept
            .key_credentials
            .values()
            .flat_map(BTreeMap::values)
            .any(|held| held.id == credential.id);
        if held {
            return Ok(false);
        }
        self.undo_credentials_on_rollback(transaction, &kept, account)?;
        kept.key_credentials
            .entry(*account)
            .or_default()
            .insert(*key, credential.clone());

        Ok(true)
    }

    async fn credentials_of(
        &self,
        account: &AccountId,
    ) -> Result<Vec<(KeyId, KeyCredential)>, SecretsError> {
        Ok(self
            .kept()
            .key_credentials
            .get(account)
            .map(|held| {
                held.iter()
                    .map(|(key, credential)| (*key, credential.clone()))
                    .collect()
            })
            .unwrap_or_default())
    }

    async fn renew_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
        written: &str,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        let held = kept
            .key_credentials
            .get(account)
            .is_some_and(|held| held.contains_key(key));
        if !held {
            return Ok(false);
        }
        self.undo_credentials_on_rollback(transaction, &kept, account)?;
        if let Some(credential) = kept
            .key_credentials
            .get_mut(account)
            .and_then(|held| held.get_mut(key))
        {
            written.clone_into(&mut credential.written);
        }

        Ok(true)
    }

    async fn forget_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        self.undo_credentials_on_rollback(transaction, &kept, account)?;
        if let Some(held) = kept.key_credentials.get_mut(account) {
            held.remove(key);
        }

        Ok(())
    }
    async fn forget_credentials_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        self.undo_credentials_on_rollback(transaction, &kept, account)?;
        kept.key_credentials.remove(account);

        Ok(())
    }
}
