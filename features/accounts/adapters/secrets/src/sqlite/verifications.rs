use accounts_core::{
    AccountId, Attempt, CodeDigest, CodePurpose, PendingVerification, SecretsError, Verifications,
};
use async_trait::async_trait;
use clock::text;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use time::OffsetDateTime;
use transacting::Transaction;

use super::SqliteSecrets;

const ISSUE: &str = "
    INSERT INTO account_codes (account, purpose, digest, until, tried)
    VALUES (?1, ?2, ?3, ?4, ?5)
    ON CONFLICT (account, purpose) DO UPDATE
    SET digest = excluded.digest,
        until = excluded.until,
        tried = excluded.tried
";

const ATTEMPT: &str = "
    UPDATE account_codes
    SET tried = tried + 1
    WHERE account = ?1 AND purpose = ?2 AND tried < ?3
    RETURNING digest, until, tried
";

const ISSUED: &str = "SELECT count(*) FROM account_codes WHERE account = ?1 AND purpose = ?2";

const FORGET_CODES_RUN_OUT: &str = "
    DELETE FROM account_codes WHERE (account, purpose) IN (
        SELECT account, purpose FROM account_codes
        WHERE until < ?1
        ORDER BY until, account, purpose
        LIMIT ?2
    )
";

const CLOSE: &str = "DELETE FROM account_codes WHERE account = ?1 AND purpose = ?2 AND digest = ?3";

const FORGET_CODES: &str = "DELETE FROM account_codes WHERE account = ?1";

fn to_pending(row: &SqliteRow) -> Result<PendingVerification, SecretsError> {
    let digest: String = row.try_get("digest").map_err(SecretsError::backend)?;
    let until: String = row.try_get("until").map_err(SecretsError::backend)?;
    let tried: i64 = row.try_get("tried").map_err(SecretsError::backend)?;

    Ok(PendingVerification {
        digest: CodeDigest::kept(digest),
        until: text::read(&until).ok_or_else(|| {
            SecretsError::Backend(format!("until holds {until:?}, which is no time").into())
        })?,
        tried: u32::try_from(tried).map_err(SecretsError::backend)?,
    })
}

#[async_trait]
impl Verifications for SqliteSecrets {
    async fn issue(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        pending: &PendingVerification,
    ) -> Result<(), SecretsError> {
        sqlx::query(ISSUE)
            .bind(account.to_string())
            .bind(purpose.as_str())
            .bind(pending.digest.as_str())
            .bind(text::written(pending.until))
            .bind(i64::from(pending.tried))
            .execute(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn attempt(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        within: u32,
    ) -> Result<Attempt, SecretsError> {
        let counted = sqlx::query(ATTEMPT)
            .bind(account.to_string())
            .bind(purpose.as_str())
            .bind(i64::from(within))
            .fetch_optional(
                transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?,
            )
            .await
            .map_err(SecretsError::backend)?;
        if let Some(counted) = counted {
            return Ok(Attempt::Counted(to_pending(&counted)?));
        }

        let issued: i64 = sqlx::query_scalar(ISSUED)
            .bind(account.to_string())
            .bind(purpose.as_str())
            .fetch_one(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(match issued {
            0 => Attempt::Nothing,
            _ => Attempt::Exhausted,
        })
    }

    async fn close(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        digest: &CodeDigest,
    ) -> Result<bool, SecretsError> {
        let closed = sqlx::query(CLOSE)
            .bind(account.to_string())
            .bind(purpose.as_str())
            .bind(digest.as_str())
            .execute(transacting::sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(closed.rows_affected() > 0)
    }
    async fn forget_codes_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        super::forget_rows_of(transaction, account, &[FORGET_CODES]).await
    }

    async fn forget_codes_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        Ok(sqlx::query(FORGET_CODES_RUN_OUT)
            .bind(text::written(before))
            .bind(i64::try_from(at_most).map_err(SecretsError::backend)?)
            .execute(&self.pool)
            .await
            .map_err(SecretsError::backend)?
            .rows_affected())
    }
}
