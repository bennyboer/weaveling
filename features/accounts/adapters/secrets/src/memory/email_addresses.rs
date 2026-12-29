use accounts_core::{AccountId, EmailAddress, EmailAddresses, SecretsError};
use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;

use super::InMemorySecrets;

#[async_trait]
impl EmailAddresses for InMemorySecrets {
    async fn claim(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        if kept.email_addresses.contains_key(email) {
            return Err(SecretsError::Taken);
        }
        let claimed = email.clone();
        self.undo_on_rollback(transaction, move |kept| {
            kept.email_addresses.remove(&claimed);
        })?;
        kept.email_addresses.insert(email.clone(), (*account, at));

        Ok(())
    }

    async fn take_over(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        from: &AccountId,
        to: &AccountId,
        claimed_before: OffsetDateTime,
        at: OffsetDateTime,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        match kept
            .email_addresses
            .get(email)
            .copied()
            .filter(|claim| claim.0 == *from && claim.1 < claimed_before)
        {
            Some(claim) => {
                let claimed = email.clone();
                self.undo_on_rollback(transaction, move |kept| {
                    kept.email_addresses.insert(claimed, claim);
                })?;
                kept.email_addresses.insert(email.clone(), (*to, at));
                Ok(true)
            }
            None => Ok(false),
        }
    }

    async fn holder(
        &self,
        _within: Option<&mut Transaction>,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, SecretsError> {
        Ok(self
            .kept()
            .email_addresses
            .get(email)
            .map(|(account, _)| *account))
    }

    async fn release(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        let Some(claim) = kept.email_addresses.get(email).copied() else {
            return Ok(());
        };
        if claim.0 != *account {
            return Ok(());
        }

        let claimed = email.clone();
        self.undo_on_rollback(transaction, move |kept| {
            kept.email_addresses.insert(claimed, claim);
        })?;
        kept.email_addresses.remove(email);

        Ok(())
    }
}
