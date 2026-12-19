use accounts_core::{AccountId, Dismissal, Operators, SecretsError, TokenDigest};
use async_trait::async_trait;
use transacting::Transaction;

use super::SqliteSecrets;

const KEEP_CODE: &str = "
    INSERT INTO account_operator_code (digest)
    SELECT ?1
    WHERE NOT EXISTS (SELECT 1 FROM account_operators)
    ON CONFLICT (single) DO UPDATE
    SET digest = EXCLUDED.digest, held_for = NULL
";

const HOLD_CODE: &str = "
    UPDATE account_operator_code SET held_for = ?2
    WHERE digest = ?1 AND held_for IS NULL AND NOT EXISTS (SELECT 1 FROM account_operators)
";

const HOLDS_CODE: &str = "SELECT EXISTS (SELECT 1 FROM account_operator_code WHERE digest = ?1)";

const TAKE_CODE: &str = "
    DELETE FROM account_operator_code
    WHERE digest = ?1 AND (held_for IS NULL OR held_for = ?2)
    AND NOT EXISTS (SELECT 1 FROM account_operators)
";

const APPOINT: &str = "
    INSERT INTO account_operators (account)
    VALUES (?1)
    ON CONFLICT (account) DO NOTHING
";

const DISMISS_UNLESS_LAST: &str = "
    DELETE FROM account_operators
    WHERE account = ?1 AND (SELECT count(*) FROM account_operators) > 1
";

const APPOINTED: &str = "SELECT EXISTS (SELECT 1 FROM account_operators WHERE account = ?1)";

const ANY_APPOINTED: &str = "SELECT EXISTS (SELECT 1 FROM account_operators)";

#[async_trait]
impl Operators for SqliteSecrets {
    async fn keep_code(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<bool, SecretsError> {
        let kept = sqlx::query(KEEP_CODE)
            .bind(digest.as_str())
            .execute(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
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
            .execute(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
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
            .execute(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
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
            .execute(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn dismiss(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Dismissal, SecretsError> {
        let done = sqlx::query(DISMISS_UNLESS_LAST)
            .bind(account.to_string())
            .execute(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;
        if done.rows_affected() == 1 {
            return Ok(Dismissal::Dismissed);
        }
        let appointed: bool = sqlx::query_scalar(APPOINTED)
            .bind(account.to_string())
            .fetch_one(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(if appointed {
            Dismissal::LastOne
        } else {
            Dismissal::NotAppointed
        })
    }

    async fn is_appointed(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<bool, SecretsError> {
        sqlx::query_scalar(APPOINTED)
            .bind(account.to_string())
            .fetch_one(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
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
