use accounts_core::{
    AccountId, KeptTotp, RecoveryCodeHash, SealedTotpSecret, SecondFactors, SecondStepWay,
    SecretsError, TotpStep,
};
use async_trait::async_trait;
use transactions::Transaction;

use super::{InMemorySecrets, KeptTotpSecrets};

#[async_trait]
impl SecondFactors for InMemorySecrets {
    async fn begin_setting_up(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        secret: &SealedTotpSecret,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        self.undo_totp_on_rollback(transaction, &kept, account)?;
        kept.totps.entry(*account).or_default().being_set_up = Some(secret.clone());

        Ok(())
    }

    async fn totp_being_set_up(
        &self,
        account: &AccountId,
    ) -> Result<Option<SealedTotpSecret>, SecretsError> {
        Ok(self
            .kept()
            .totps
            .get(account)
            .and_then(|factor| factor.being_set_up.clone()))
    }

    async fn finish_setting_up(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        being_set_up: &SealedTotpSecret,
        accepted: TotpStep,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        let still_being_set_up = kept
            .totps
            .get(account)
            .is_some_and(|factor| factor.being_set_up.as_ref() == Some(being_set_up));
        if !still_being_set_up {
            return Ok(false);
        }
        self.undo_totp_on_rollback(transaction, &kept, account)?;
        kept.totps.insert(
            *account,
            KeptTotpSecrets {
                in_use: Some(KeptTotp {
                    secret: being_set_up.clone(),
                    last_accepted: accepted,
                }),
                being_set_up: None,
            },
        );

        Ok(true)
    }

    async fn totp_of(&self, account: &AccountId) -> Result<Option<KeptTotp>, SecretsError> {
        Ok(self
            .kept()
            .totps
            .get(account)
            .and_then(|factor| factor.in_use.clone()))
    }

    async fn accept_step(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        step: TotpStep,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        let later = kept
            .totps
            .get(account)
            .and_then(|factor| factor.in_use.as_ref())
            .is_some_and(|in_use| step > in_use.last_accepted);
        if !later {
            return Ok(false);
        }
        self.undo_totp_on_rollback(transaction, &kept, account)?;
        if let Some(in_use) = kept
            .totps
            .get_mut(account)
            .and_then(|factor| factor.in_use.as_mut())
        {
            in_use.last_accepted = step;
        }

        Ok(true)
    }

    async fn keep_recovery_codes(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        codes: &[RecoveryCodeHash],
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        self.undo_totp_on_rollback(transaction, &kept, account)?;
        kept.recovery_codes.insert(*account, codes.to_vec());

        Ok(())
    }

    async fn recovery_codes_of(
        &self,
        account: &AccountId,
    ) -> Result<Vec<RecoveryCodeHash>, SecretsError> {
        Ok(self
            .kept()
            .recovery_codes
            .get(account)
            .cloned()
            .unwrap_or_default())
    }

    async fn use_recovery_code(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        code: &RecoveryCodeHash,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        let held = kept
            .recovery_codes
            .get(account)
            .is_some_and(|codes| codes.contains(code));
        if !held {
            return Ok(false);
        }
        self.undo_totp_on_rollback(transaction, &kept, account)?;
        if let Some(codes) = kept.recovery_codes.get_mut(account) {
            codes.retain(|kept| kept != code);
        }

        Ok(true)
    }

    async fn forget_totp(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        self.undo_totp_on_rollback(transaction, &kept, account)?;
        kept.totps.remove(account);

        Ok(())
    }

    async fn forget_recovery_codes(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        self.undo_totp_on_rollback(transaction, &kept, account)?;
        kept.recovery_codes.remove(account);

        Ok(())
    }

    async fn note_answered_by(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        way: SecondStepWay,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        let holder = *account;
        let before = kept.answered_last_by.get(account).copied();
        self.undo_on_rollback(transaction, move |kept| {
            super::restore(&mut kept.answered_last_by, holder, before);
        })?;
        kept.answered_last_by.insert(*account, way);

        Ok(())
    }

    async fn answered_last_by(
        &self,
        account: &AccountId,
    ) -> Result<Option<SecondStepWay>, SecretsError> {
        Ok(self.kept().answered_last_by.get(account).copied())
    }
    async fn forget_second_factors_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        self.undo_totp_on_rollback(transaction, &kept, account)?;
        let holder = *account;
        let answered = kept.answered_last_by.remove(account);
        self.undo_on_rollback(transaction, move |kept| {
            super::restore(&mut kept.answered_last_by, holder, answered);
        })?;
        kept.totps.remove(account);
        kept.recovery_codes.remove(account);

        Ok(())
    }
}
