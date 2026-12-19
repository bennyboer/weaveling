use accounts_core::{AccountId, Dismissal, Operators, SecretsError, TokenDigest};
use async_trait::async_trait;
use transacting::Transaction;

use super::PostgresSecrets;

const KEEP_CODE: &str = "
    INSERT INTO account_operator_code (digest)
    SELECT $1
    WHERE NOT EXISTS (SELECT 1 FROM account_operators)
    ON CONFLICT (single) DO UPDATE
    SET digest = EXCLUDED.digest, held_for = NULL
";

const HOLD_CODE: &str = "
    UPDATE account_operator_code SET held_for = $2
    WHERE digest = $1 AND held_for IS NULL AND NOT EXISTS (SELECT 1 FROM account_operators)
";

const HOLDS_CODE: &str = "SELECT EXISTS (SELECT 1 FROM account_operator_code WHERE digest = $1)";

const TAKE_CODE: &str = "
    DELETE FROM account_operator_code
    WHERE digest = $1 AND (held_for IS NULL OR held_for = $2)
    AND NOT EXISTS (SELECT 1 FROM account_operators)
";

const APPOINT: &str = "
    INSERT INTO account_operators (account)
    VALUES ($1)
    ON CONFLICT (account) DO NOTHING
";

const EVERY_OPERATOR: &str = "SELECT account FROM account_operators";

const DISMISS: &str = "DELETE FROM account_operators WHERE account = $1";

const ANY_APPOINTED: &str = "SELECT EXISTS (SELECT 1 FROM account_operators)";

const APPOINTED: &str = "SELECT EXISTS (SELECT 1 FROM account_operators WHERE account = $1)";

#[async_trait]
impl Operators for PostgresSecrets {
    async fn keep_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<bool, SecretsError> {
        let kept = sqlx::query(KEEP_CODE)
            .bind(digest.as_str())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(kept.rows_affected() == 1)
    }

    async fn holds_code(&self, digest: &TokenDigest) -> Result<bool, SecretsError> {
        sqlx::query_scalar(HOLDS_CODE)
            .bind(digest.as_str())
            .fetch_one(&self.pool)
            .await
            .map_err(SecretsError::backend)
    }

    async fn hold_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        let held = sqlx::query(HOLD_CODE)
            .bind(digest.as_str())
            .bind(account.to_string())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(held.rows_affected() == 1)
    }

    async fn take_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        let done = sqlx::query(TAKE_CODE)
            .bind(digest.as_str())
            .bind(account.to_string())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(done.rows_affected() == 1)
    }

    async fn appoint(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        sqlx::query(APPOINT)
            .bind(account.to_string())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn dismiss(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Dismissal, SecretsError> {
        let appointed: Vec<String> = sqlx::query_scalar(EVERY_OPERATOR)
            .fetch_all(
                transacting::postgres::connection(transaction).map_err(SecretsError::backend)?,
            )
            .await
            .map_err(SecretsError::backend)?;
        let dismissal = if !appointed.contains(&account.to_string()) {
            Dismissal::NotAppointed
        } else if appointed.len() == 1 {
            Dismissal::LastOne
        } else {
            sqlx::query(DISMISS)
                .bind(account.to_string())
                .execute(
                    transacting::postgres::connection(transaction)
                        .map_err(SecretsError::backend)?,
                )
                .await
                .map_err(SecretsError::backend)?;
            Dismissal::Dismissed
        };

        Ok(dismissal)
    }

    async fn is_appointed(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        sqlx::query_scalar(APPOINTED)
            .bind(account.to_string())
            .fetch_one(
                transacting::postgres::connection(transaction).map_err(SecretsError::backend)?,
            )
            .await
            .map_err(SecretsError::backend)
    }

    async fn any_appointed(&self) -> Result<bool, SecretsError> {
        sqlx::query_scalar(ANY_APPOINTED)
            .fetch_one(&self.pool)
            .await
            .map_err(SecretsError::backend)
    }
}
