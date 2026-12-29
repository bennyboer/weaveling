use accounts_core::{AccountId, EmailAddress, EmailAddresses, SecretsError};
use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

use super::PostgresSecrets;

const CLAIM: &str = "
    INSERT INTO account_email_addresses (email, account, claimed_at)
    VALUES ($1, $2, $3)
    ON CONFLICT (email) DO NOTHING
";

const TAKE_OVER: &str = "
    UPDATE account_email_addresses
    SET account = $3, claimed_at = $5
    WHERE email = $1 AND account = $2 AND claimed_at < $4
";

const HOLDER: &str = "SELECT account FROM account_email_addresses WHERE email = $1";

const RELEASE: &str = "DELETE FROM account_email_addresses WHERE email = $1 AND account = $2";

#[async_trait]
impl EmailAddresses for PostgresSecrets {
    async fn claim(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        let done = sqlx::query(CLAIM)
            .bind(email.as_str())
            .bind(account.to_string())
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        match done.rows_affected() {
            0 => Err(SecretsError::Taken),
            _ => Ok(()),
        }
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
        let done = sqlx::query(TAKE_OVER)
            .bind(email.as_str())
            .bind(from.to_string())
            .bind(to.to_string())
            .bind(clock::in_microseconds(claimed_before))
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(done.rows_affected() == 1)
    }

    async fn holder(
        &self,
        within: Option<&mut Transaction>,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, SecretsError> {
        let held: Option<String> = sqlx::query_scalar(HOLDER)
            .bind(email.as_str())
            .fetch_optional(postgres::reader(within, &self.pool).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        held.map(|account| account.parse().map_err(SecretsError::backend))
            .transpose()
    }

    async fn release(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        sqlx::query(RELEASE)
            .bind(email.as_str())
            .bind(account.to_string())
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }
}
