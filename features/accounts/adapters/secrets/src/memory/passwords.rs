use accounts_core::{AccountId, PasswordHash, Passwords, SecretsError};
use async_trait::async_trait;
use transactions::Transaction;

use super::InMemorySecrets;

#[async_trait]
impl Passwords for InMemorySecrets {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        password: &PasswordHash,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        let before = kept.passwords.get(account).cloned();

        let holder = *account;
        self.undo_on_rollback(transaction, move |kept| match before {
            Some(before) => {
                kept.passwords.insert(holder, before);
            }
            None => {
                kept.passwords.remove(&holder);
            }
        })?;
        kept.passwords.insert(*account, password.clone());

        Ok(())
    }

    async fn of(&self, account: &AccountId) -> Result<Option<PasswordHash>, SecretsError> {
        Ok(self.kept().passwords.get(account).cloned())
    }
    async fn forget_password_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let forgotten = self.kept().passwords.remove(account);
        let holder = *account;
        self.undo_on_rollback(transaction, move |kept| {
            super::restore(&mut kept.passwords, holder, forgotten);
        })
    }
}
