use accounts_core::{AccountId, Dismissal, Operators, SecretsError, TokenDigest};
use async_trait::async_trait;
use transactions::Transaction;

use super::InMemorySecrets;

#[async_trait]
impl Operators for InMemorySecrets {
    async fn keep_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        if !kept.operators.is_empty() {
            return Ok(false);
        }
        let replaced = kept.operator_code.replace((digest.clone(), None));
        drop(kept);
        self.undo_on_rollback(transaction, move |kept| {
            kept.operator_code = replaced;
        })?;

        Ok(true)
    }

    async fn holds_code(&self, digest: &TokenDigest) -> Result<bool, SecretsError> {
        Ok(self
            .kept()
            .operator_code
            .as_ref()
            .is_some_and(|(kept, _)| kept == digest))
    }

    async fn hold_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        if !kept.operators.is_empty() {
            return Ok(false);
        }
        let Some((kept_digest, held_for)) = kept.operator_code.as_mut() else {
            return Ok(false);
        };
        if kept_digest != digest || held_for.is_some() {
            return Ok(false);
        }
        *held_for = Some(*account);
        drop(kept);
        self.undo_on_rollback(transaction, move |kept| {
            if let Some((_, held_for)) = kept.operator_code.as_mut() {
                *held_for = None;
            }
        })?;

        Ok(true)
    }

    async fn take_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        let takes = kept.operators.is_empty()
            && kept.operator_code.as_ref().is_some_and(|(kept, held_for)| {
                kept == digest && held_for.is_none_or(|held_for| held_for == *account)
            });
        if !takes {
            return Ok(false);
        }
        let taken = kept.operator_code.take();
        self.undo_on_rollback(transaction, move |kept| {
            kept.operator_code = taken;
        })?;

        Ok(true)
    }

    async fn appoint(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let appointed = self.kept().operators.insert(*account);
        let account = *account;
        self.undo_on_rollback(transaction, move |kept| {
            if appointed {
                kept.operators.remove(&account);
            }
        })
    }

    async fn dismiss(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Dismissal, SecretsError> {
        let mut kept = self.kept();
        if !kept.operators.contains(account) {
            return Ok(Dismissal::NotAppointed);
        }
        if kept.operators.len() == 1 {
            return Ok(Dismissal::LastOne);
        }
        kept.operators.remove(account);
        let dismissed = *account;
        self.undo_on_rollback(transaction, move |kept| {
            kept.operators.insert(dismissed);
        })?;

        Ok(Dismissal::Dismissed)
    }

    async fn is_appointed(
        &self,
        _transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        Ok(self.kept().operators.contains(account))
    }

    async fn any_appointed(&self) -> Result<bool, SecretsError> {
        Ok(!self.kept().operators.is_empty())
    }
}
