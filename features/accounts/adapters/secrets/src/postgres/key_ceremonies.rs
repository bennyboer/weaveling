use accounts_core::{AccountId, CeremonyKind, KeyCeremoniesUnderWay, SecretsError, TokenDigest};
use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

use super::PostgresSecrets;

const HOLD_CEREMONY: &str = "
    INSERT INTO account_key_ceremonies (account, kind, owing, written, begun_at)
    VALUES ($1, $2, $3, $4, $5)
    ON CONFLICT (account, kind) DO UPDATE
    SET owing = excluded.owing, written = excluded.written, begun_at = excluded.begun_at
";

const TAKE_CEREMONY: &str = "
    DELETE FROM account_key_ceremonies
    WHERE account = $1 AND kind = $2 AND owing IS NOT DISTINCT FROM $3
    RETURNING written, begun_at
";

const SIGN_IN_USED: &str =
    "SELECT EXISTS (SELECT 1 FROM account_passkey_sign_ins_used WHERE sign_in = $1)";

const FIRST_USE_OF_SIGN_IN: &str = "
    INSERT INTO account_passkey_sign_ins_used (sign_in, begun_at) VALUES ($1, $2)
    ON CONFLICT DO NOTHING
";

const FORGET_CEREMONIES_BEGUN_BEFORE: &str = "
    DELETE FROM account_key_ceremonies WHERE (account, kind) IN (
        SELECT account, kind FROM account_key_ceremonies
        WHERE begun_at < $1
        ORDER BY begun_at, account, kind
        LIMIT $2
    )
";

const FORGET_SIGN_INS_BEGUN_BEFORE: &str = "
    DELETE FROM account_passkey_sign_ins_used WHERE sign_in IN (
        SELECT sign_in FROM account_passkey_sign_ins_used
        WHERE begun_at < $1
        ORDER BY begun_at, sign_in
        LIMIT $2
    )
";

#[async_trait]
impl KeyCeremoniesUnderWay for PostgresSecrets {
    async fn hold_ceremony(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
        written: &str,
        begun_at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        sqlx::query(HOLD_CEREMONY)
            .bind(account.to_string())
            .bind(kind.as_str())
            .bind(owing.map(TokenDigest::as_str))
            .bind(written)
            .bind(clock::in_microseconds(begun_at))
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn take_ceremony(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
    ) -> Result<Option<(String, OffsetDateTime)>, SecretsError> {
        let taken: Option<(String, i64)> = sqlx::query_as(TAKE_CEREMONY)
            .bind(account.to_string())
            .bind(kind.as_str())
            .bind(owing.map(TokenDigest::as_str))
            .fetch_optional(postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        taken
            .map(|(written, begun_at)| Ok((written, crate::moments::read("begun_at", begun_at)?)))
            .transpose()
    }

    async fn sign_in_used(&self, sign_in: &TokenDigest) -> Result<bool, SecretsError> {
        sqlx::query_scalar(SIGN_IN_USED)
            .bind(sign_in.as_str())
            .fetch_one(&self.pool)
            .await
            .map_err(SecretsError::backend)
    }

    async fn first_use_of_sign_in(
        &self,
        transaction: &mut Transaction,
        sign_in: &TokenDigest,
        begun_at: OffsetDateTime,
    ) -> Result<bool, SecretsError> {
        Ok(sqlx::query(FIRST_USE_OF_SIGN_IN)
            .bind(sign_in.as_str())
            .bind(clock::in_microseconds(begun_at))
            .execute(postgres::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?
            .rows_affected()
            == 1)
    }

    async fn forget_ceremonies_begun_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        let mut forgotten = 0;
        for query in [FORGET_CEREMONIES_BEGUN_BEFORE, FORGET_SIGN_INS_BEGUN_BEFORE] {
            forgotten += sqlx::query(query)
                .bind(clock::in_microseconds(before))
                .bind(i64::try_from(at_most).map_err(SecretsError::backend)?)
                .execute(&self.pool)
                .await
                .map_err(SecretsError::backend)?
                .rows_affected();
        }

        Ok(forgotten)
    }
}
