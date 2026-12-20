use accounts_core::{AccountId, KeyCredential, KeyCredentials, KeyId, SecretsError};
use async_trait::async_trait;
use sqlx::Row;
use sqlx::postgres::PgRow;
use transacting::Transaction;

use super::PostgresSecrets;

const FORGET_CREDENTIALS: &str = "DELETE FROM account_key_credentials WHERE account = $1";

const KEEP_CREDENTIAL: &str = "
    INSERT INTO account_key_credentials (account, key, credential_id, written)
    VALUES ($1, $2, $3, $4)
    ON CONFLICT DO NOTHING
";

const CREDENTIALS_OF: &str = "SELECT key, credential_id, written FROM account_key_credentials WHERE account = $1 ORDER BY key";

const RENEW_CREDENTIAL: &str =
    "UPDATE account_key_credentials SET written = $3 WHERE account = $1 AND key = $2";

const FORGET_CREDENTIAL: &str =
    "DELETE FROM account_key_credentials WHERE account = $1 AND key = $2";

fn to_credential(row: &PgRow) -> Result<(KeyId, KeyCredential), SecretsError> {
    let key: String = row.try_get("key").map_err(SecretsError::backend)?;

    Ok((
        key.parse().map_err(SecretsError::backend)?,
        KeyCredential {
            id: row
                .try_get("credential_id")
                .map_err(SecretsError::backend)?,
            written: row.try_get("written").map_err(SecretsError::backend)?,
        },
    ))
}

#[async_trait]
impl KeyCredentials for PostgresSecrets {
    async fn keep_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
        credential: &KeyCredential,
    ) -> Result<bool, SecretsError> {
        let kept = sqlx::query(KEEP_CREDENTIAL)
            .bind(account.to_string())
            .bind(key.to_string())
            .bind(credential.id.as_slice())
            .bind(credential.written.as_str())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(kept.rows_affected() == 1)
    }

    async fn credentials_of(
        &self,
        account: &AccountId,
    ) -> Result<Vec<(KeyId, KeyCredential)>, SecretsError> {
        sqlx::query(CREDENTIALS_OF)
            .bind(account.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(SecretsError::backend)?
            .iter()
            .map(to_credential)
            .collect()
    }

    async fn renew_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
        written: &str,
    ) -> Result<bool, SecretsError> {
        let renewed = sqlx::query(RENEW_CREDENTIAL)
            .bind(account.to_string())
            .bind(key.to_string())
            .bind(written)
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(renewed.rows_affected() == 1)
    }

    async fn forget_credential(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        key: &KeyId,
    ) -> Result<(), SecretsError> {
        sqlx::query(FORGET_CREDENTIAL)
            .bind(account.to_string())
            .bind(key.to_string())
            .execute(transacting::postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }
    async fn forget_credentials_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        super::forget_rows_of(transaction, account, &[FORGET_CREDENTIALS]).await
    }
}
