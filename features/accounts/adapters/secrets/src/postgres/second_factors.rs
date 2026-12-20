use accounts_core::{
    AccountId, KeptTotp, RecoveryCodeHash, SealedTotpSecret, SecondFactors, SecondStepWay,
    SecretsError, TotpStep,
};
use async_trait::async_trait;
use sqlx::Row;
use sqlx::postgres::PgRow;
use transacting::Transaction;

use super::PostgresSecrets;

const BEGIN_SETTING_UP: &str = "
    INSERT INTO account_totps (account, secret_being_set_up)
    VALUES ($1, $2)
    ON CONFLICT (account) DO UPDATE
    SET secret_being_set_up = EXCLUDED.secret_being_set_up
";

const TOTP_BEING_SET_UP: &str = "SELECT secret_being_set_up FROM account_totps WHERE account = $1 AND secret_being_set_up IS NOT NULL";

const FINISH_SETTING_UP: &str = "
    UPDATE account_totps
    SET secret_in_use = secret_being_set_up, secret_being_set_up = NULL, last_step = $3
    WHERE account = $1 AND secret_being_set_up = $2
";

const TOTP_OF: &str = "SELECT secret_in_use, last_step FROM account_totps WHERE account = $1 AND secret_in_use IS NOT NULL";

const ACCEPT_STEP: &str = "
    UPDATE account_totps
    SET last_step = $2
    WHERE account = $1 AND secret_in_use IS NOT NULL AND last_step < $2
";

const FORGET_RECOVERY_CODES: &str = "DELETE FROM account_recovery_codes WHERE account = $1";

const KEEP_RECOVERY_CODE: &str =
    "INSERT INTO account_recovery_codes (account, code_hash) VALUES ($1, $2)";

const RECOVERY_CODES_OF: &str =
    "SELECT code_hash FROM account_recovery_codes WHERE account = $1 ORDER BY code_hash";

const USE_RECOVERY_CODE: &str =
    "DELETE FROM account_recovery_codes WHERE account = $1 AND code_hash = $2";

const FORGET_TOTP: &str = "DELETE FROM account_totps WHERE account = $1";

const NOTE_ANSWERED_BY: &str = "
    INSERT INTO account_second_steps (account, answered_last_by)
    VALUES ($1, $2)
    ON CONFLICT (account) DO UPDATE
    SET answered_last_by = EXCLUDED.answered_last_by
";

const ANSWERED_LAST_BY: &str =
    "SELECT answered_last_by FROM account_second_steps WHERE account = $1";

const FORGET_ANSWERED_BY: &str = "DELETE FROM account_second_steps WHERE account = $1";

fn to_step(step: i64) -> Result<TotpStep, SecretsError> {
    u64::try_from(step)
        .map(TotpStep::kept)
        .map_err(SecretsError::backend)
}

fn written_step(step: TotpStep) -> Result<i64, SecretsError> {
    i64::try_from(step.get()).map_err(SecretsError::backend)
}

fn to_totp(row: &PgRow) -> Result<KeptTotp, SecretsError> {
    let secret: Vec<u8> = row
        .try_get("secret_in_use")
        .map_err(SecretsError::backend)?;
    let last_step: i64 = row.try_get("last_step").map_err(SecretsError::backend)?;

    Ok(KeptTotp {
        secret: SealedTotpSecret::kept(secret),
        last_accepted: to_step(last_step)?,
    })
}

#[async_trait]
impl SecondFactors for PostgresSecrets {
    async fn begin_setting_up(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        secret: &SealedTotpSecret,
    ) -> Result<(), SecretsError> {
        sqlx::query(BEGIN_SETTING_UP)
            .bind(account.to_string())
            .bind(secret.as_bytes())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn totp_being_set_up(
        &self,
        account: &AccountId,
    ) -> Result<Option<SealedTotpSecret>, SecretsError> {
        let being_set_up: Option<Vec<u8>> = sqlx::query_scalar(TOTP_BEING_SET_UP)
            .bind(account.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(SecretsError::backend)?;

        Ok(being_set_up.map(SealedTotpSecret::kept))
    }

    async fn finish_setting_up(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        being_set_up: &SealedTotpSecret,
        accepted: TotpStep,
    ) -> Result<bool, SecretsError> {
        let done = sqlx::query(FINISH_SETTING_UP)
            .bind(account.to_string())
            .bind(being_set_up.as_bytes())
            .bind(written_step(accepted)?)
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(done.rows_affected() == 1)
    }

    async fn totp_of(&self, account: &AccountId) -> Result<Option<KeptTotp>, SecretsError> {
        sqlx::query(TOTP_OF)
            .bind(account.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(SecretsError::backend)?
            .map(|row| to_totp(&row))
            .transpose()
    }

    async fn accept_step(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        step: TotpStep,
    ) -> Result<bool, SecretsError> {
        let done = sqlx::query(ACCEPT_STEP)
            .bind(account.to_string())
            .bind(written_step(step)?)
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(done.rows_affected() == 1)
    }

    async fn keep_recovery_codes(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        codes: &[RecoveryCodeHash],
    ) -> Result<(), SecretsError> {
        sqlx::query(FORGET_RECOVERY_CODES)
            .bind(account.to_string())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;
        for code in codes {
            sqlx::query(KEEP_RECOVERY_CODE)
                .bind(account.to_string())
                .bind(code.as_str())
                .execute(
                    transacting::postgres::connection(transaction)
                        .map_err(SecretsError::backend)?,
                )
                .await
                .map_err(SecretsError::backend)?;
        }

        Ok(())
    }

    async fn note_answered_by(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        way: SecondStepWay,
    ) -> Result<(), SecretsError> {
        sqlx::query(NOTE_ANSWERED_BY)
            .bind(account.to_string())
            .bind(written_way(way))
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn answered_last_by(
        &self,
        account: &AccountId,
    ) -> Result<Option<SecondStepWay>, SecretsError> {
        let written: Option<String> = sqlx::query_scalar(ANSWERED_LAST_BY)
            .bind(account.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(SecretsError::backend)?;

        Ok(written.as_deref().and_then(read_way))
    }

    async fn recovery_codes_of(
        &self,
        account: &AccountId,
    ) -> Result<Vec<RecoveryCodeHash>, SecretsError> {
        let kept: Vec<String> = sqlx::query_scalar(RECOVERY_CODES_OF)
            .bind(account.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(SecretsError::backend)?;

        Ok(kept.into_iter().map(RecoveryCodeHash::kept).collect())
    }

    async fn use_recovery_code(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        code: &RecoveryCodeHash,
    ) -> Result<bool, SecretsError> {
        let done = sqlx::query(USE_RECOVERY_CODE)
            .bind(account.to_string())
            .bind(code.as_str())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(done.rows_affected() == 1)
    }

    async fn forget_totp(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        sqlx::query(FORGET_TOTP)
            .bind(account.to_string())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn forget_recovery_codes(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        sqlx::query(FORGET_RECOVERY_CODES)
            .bind(account.to_string())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }
    async fn forget_second_factors_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        super::forget_rows_of(
            transaction,
            account,
            &[FORGET_TOTP, FORGET_RECOVERY_CODES, FORGET_ANSWERED_BY],
        )
        .await
    }
}

fn written_way(way: SecondStepWay) -> &'static str {
    match way {
        SecondStepWay::Totp => "totp",
        SecondStepWay::Key => "key",
    }
}

fn read_way(written: &str) -> Option<SecondStepWay> {
    match written {
        "totp" => Some(SecondStepWay::Totp),
        "key" => Some(SecondStepWay::Key),
        _ => None,
    }
}
