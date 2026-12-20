use accounts_core::{AccountId, SecretsError, Session, Sessions, Stage, TokenDigest};
use async_trait::async_trait;
use clock::text;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use super::SqliteSecrets;

const OPEN: &str = "
    INSERT INTO account_sessions (digest, account, stage, begun, until)
    VALUES (?1, ?2, ?3, ?4, ?5)
";

const FIND: &str = "SELECT account, stage, begun, until FROM account_sessions WHERE digest = ?1";

const FORGET_SESSIONS_RUN_OUT: &str = "
    DELETE FROM account_sessions WHERE digest IN (
        SELECT digest FROM account_sessions
        WHERE until < ?1
        ORDER BY until, digest
        LIMIT ?2
    )
";

const END_SESSION: &str = "DELETE FROM account_sessions WHERE digest = ?1";

const EXTEND_SESSION: &str =
    "UPDATE account_sessions SET until = ?2 WHERE digest = ?1 AND until < ?2";

const SIGNED_IN: &str = "signed-in";

const SECOND_FACTOR_OWED: &str = "second-factor-owed";

const DELETION_PENDING: &str = "deletion-pending";

const END_EVERY_SESSION: &str = "DELETE FROM account_sessions WHERE account = ?1";

fn to_stage_column(stage: Stage) -> &'static str {
    match stage {
        Stage::SignedIn => SIGNED_IN,
        Stage::SecondFactorOwed => SECOND_FACTOR_OWED,
        Stage::DeletionPending => DELETION_PENDING,
    }
}

fn to_session(row: &SqliteRow) -> Result<Session, SecretsError> {
    let account: String = row.try_get("account").map_err(SecretsError::backend)?;
    let stage: String = row.try_get("stage").map_err(SecretsError::backend)?;
    let begun: String = row.try_get("begun").map_err(SecretsError::backend)?;
    let begun = text::read(&begun).ok_or_else(|| {
        SecretsError::Backend(format!("begun holds {begun:?}, which is no time").into())
    })?;
    let until: String = row.try_get("until").map_err(SecretsError::backend)?;
    let until = text::read(&until).ok_or_else(|| {
        SecretsError::Backend(format!("until holds {until:?}, which is no time").into())
    })?;

    Ok(Session {
        account: account.parse().map_err(SecretsError::backend)?,
        stage: match stage.as_str() {
            SIGNED_IN => Stage::SignedIn,
            SECOND_FACTOR_OWED => Stage::SecondFactorOwed,
            DELETION_PENDING => Stage::DeletionPending,
            _ => {
                return Err(SecretsError::Backend(
                    format!("stage holds {stage:?}, which is no stage").into(),
                ));
            }
        },
        begun,
        until,
    })
}

#[async_trait]
impl Sessions for SqliteSecrets {
    async fn open(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        session: &Session,
    ) -> Result<(), SecretsError> {
        sqlx::query(OPEN)
            .bind(digest.as_str())
            .bind(session.account.to_string())
            .bind(to_stage_column(session.stage))
            .bind(text::to_text(session.begun))
            .bind(text::to_text(session.until))
            .execute(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn find(&self, digest: &TokenDigest) -> Result<Option<Session>, SecretsError> {
        sqlx::query(FIND)
            .bind(digest.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(SecretsError::backend)?
            .as_ref()
            .map(to_session)
            .transpose()
    }

    async fn extend(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        until: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        sqlx::query(EXTEND_SESSION)
            .bind(digest.as_str())
            .bind(text::to_text(until))
            .execute(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn end(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<(), SecretsError> {
        sqlx::query(END_SESSION)
            .bind(digest.as_str())
            .execute(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }
    async fn end_every_session_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        super::forget_rows_of(transaction, account, &[END_EVERY_SESSION]).await
    }

    async fn forget_sessions_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        Ok(sqlx::query(FORGET_SESSIONS_RUN_OUT)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).map_err(SecretsError::backend)?)
            .execute(&self.pool)
            .await
            .map_err(SecretsError::backend)?
            .rows_affected())
    }
}
