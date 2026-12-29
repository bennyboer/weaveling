use accounts_core::{AccountId, SecretsError, Session, Sessions, Stage, TokenDigest};
use async_trait::async_trait;
use sqlx::Row;
use sqlx::postgres::PgRow;
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

use super::PostgresSecrets;

const OPEN: &str = "
    INSERT INTO account_sessions (digest, account, stage, begun, until)
    VALUES ($1, $2, $3, $4, $5)
";

const FIND: &str = "SELECT account, stage, begun, until FROM account_sessions WHERE digest = $1";

const FORGET_SESSIONS_RUN_OUT: &str = "
    DELETE FROM account_sessions WHERE digest IN (
        SELECT digest FROM account_sessions
        WHERE until < $1
        ORDER BY until, digest
        LIMIT $2
    )
";

const KEEP_NEWEST: &str = "
    DELETE FROM account_sessions
    WHERE account = $1 AND (stage = $3) = $4 AND digest NOT IN (
        SELECT digest FROM account_sessions
        WHERE account = $1 AND (stage = $3) = $4
        ORDER BY begun DESC, digest DESC
        LIMIT $2
    )
";

const END_SESSION: &str = "DELETE FROM account_sessions WHERE digest = $1";

const EXTEND_SESSION: &str =
    "UPDATE account_sessions SET until = $2 WHERE digest = $1 AND until < $2";

const SIGNED_IN: &str = "signed-in";

const SECOND_FACTOR_OWED: &str = "second-factor-owed";

const DELETION_PENDING: &str = "deletion-pending";

const END_EVERY_SESSION: &str = "DELETE FROM account_sessions WHERE account = $1";

fn to_stage_column(stage: Stage) -> &'static str {
    match stage {
        Stage::SignedIn => SIGNED_IN,
        Stage::SecondFactorOwed => SECOND_FACTOR_OWED,
        Stage::DeletionPending => DELETION_PENDING,
    }
}

fn to_session(row: &PgRow) -> Result<Session, SecretsError> {
    let account: String = row.try_get("account").map_err(SecretsError::backend)?;
    let stage: String = row.try_get("stage").map_err(SecretsError::backend)?;
    let begun = crate::moments::read(
        "begun",
        row.try_get("begun").map_err(SecretsError::backend)?,
    )?;
    let until = crate::moments::read(
        "until",
        row.try_get("until").map_err(SecretsError::backend)?,
    )?;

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
impl Sessions for PostgresSecrets {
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
            .bind(clock::in_microseconds(session.begun))
            .bind(clock::in_microseconds(session.until))
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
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
            .bind(clock::in_microseconds(until))
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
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
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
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

    async fn keep_newest_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        owing: bool,
        keep: usize,
    ) -> Result<(), SecretsError> {
        sqlx::query(KEEP_NEWEST)
            .bind(account.to_string())
            .bind(i64::try_from(keep).map_err(SecretsError::backend)?)
            .bind(SECOND_FACTOR_OWED)
            .bind(owing)
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn forget_sessions_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        Ok(sqlx::query(FORGET_SESSIONS_RUN_OUT)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).map_err(SecretsError::backend)?)
            .execute(&self.pool)
            .await
            .map_err(SecretsError::backend)?
            .rows_affected())
    }
}
