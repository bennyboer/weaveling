use accounts_core::{AccountId, PasswordHash, Passwords, SecretsError};
use async_trait::async_trait;
use transactions::Transaction;
use transactions::postgres;

use super::PostgresSecrets;

const KEEP: &str = "
    INSERT INTO account_passwords (account, password_hash)
    VALUES ($1, $2)
    ON CONFLICT (account) DO UPDATE
    SET password_hash = EXCLUDED.password_hash
";

const PASSWORD_OF: &str = "SELECT password_hash FROM account_passwords WHERE account = $1";

const FORGET_PASSWORD: &str = "DELETE FROM account_passwords WHERE account = $1";

#[async_trait]
impl Passwords for PostgresSecrets {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        password: &PasswordHash,
    ) -> Result<(), SecretsError> {
        sqlx::query(KEEP)
            .bind(account.to_string())
            .bind(password.as_str())
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn of(&self, account: &AccountId) -> Result<Option<PasswordHash>, SecretsError> {
        let kept: Option<String> = sqlx::query_scalar(PASSWORD_OF)
            .bind(account.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(SecretsError::backend)?;

        Ok(kept.map(PasswordHash::kept))
    }
    async fn forget_password_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        super::forget_rows_of(transaction, account, &[FORGET_PASSWORD]).await
    }
}
