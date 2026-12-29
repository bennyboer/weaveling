use async_trait::async_trait;
use guests_core::{CatalogError, GuestId, GuestSession, GuestSessionDigest, GuestSessions};
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

use crate::kept;

const OPEN: &str = "
    INSERT INTO guest_sessions (digest, guest, begun_at, runs_until)
    VALUES ($1, $2, $3, $4)
    ON CONFLICT (digest) DO UPDATE
    SET guest      = EXCLUDED.guest,
        begun_at   = EXCLUDED.begun_at,
        runs_until = EXCLUDED.runs_until
";

const FIND: &str = "SELECT guest, begun_at, runs_until FROM guest_sessions WHERE digest = $1";

const END: &str = "DELETE FROM guest_sessions WHERE digest = $1";

const EXTEND: &str =
    "UPDATE guest_sessions SET runs_until = $2 WHERE digest = $1 AND runs_until < $2";

const END_THOSE_OF: &str =
    "DELETE FROM guest_sessions WHERE guest = $1 AND digest IS DISTINCT FROM $2";

const FORGET_RUN_OUT: &str = "
    DELETE FROM guest_sessions WHERE digest IN (
        SELECT digest FROM guest_sessions
        WHERE runs_until < $1
        ORDER BY runs_until, digest
        LIMIT $2
    )
";

/// The guests' sessions, on PostgreSQL, by the digest of their tokens.
pub struct PostgresGuestSessions {
    pool: PgPool,
}

impl PostgresGuestSessions {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn to_session(row: &PgRow) -> Result<GuestSession, CatalogError> {
    let guest: String = row.try_get("guest").map_err(CatalogError::backend)?;
    let begun_at = kept::to_moment(row.try_get("begun_at").map_err(CatalogError::backend)?)?;
    let runs_until = kept::to_moment(row.try_get("runs_until").map_err(CatalogError::backend)?)?;

    Ok(GuestSession {
        guest: guest
            .parse::<GuestId>()
            .map_err(|_| kept::unreadable(format!("{guest:?} is no guest")))?,
        begun: begun_at,
        until: runs_until,
    })
}

#[async_trait]
impl GuestSessions for PostgresGuestSessions {
    async fn open(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
        session: &GuestSession,
    ) -> Result<(), CatalogError> {
        sqlx::query(OPEN)
            .bind(digest.as_str())
            .bind(session.guest.to_string())
            .bind(clock::in_microseconds(session.begun))
            .bind(clock::in_microseconds(session.until))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn find(
        &self,
        digest: &GuestSessionDigest,
    ) -> Result<Option<GuestSession>, CatalogError> {
        sqlx::query(FIND)
            .bind(digest.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .as_ref()
            .map(to_session)
            .transpose()
    }

    async fn extend(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
        until: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(EXTEND)
            .bind(digest.as_str())
            .bind(clock::in_microseconds(until))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn end(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
    ) -> Result<(), CatalogError> {
        sqlx::query(END)
            .bind(digest.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn end_those_of(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        keeping: Option<&GuestSessionDigest>,
    ) -> Result<(), CatalogError> {
        sqlx::query(END_THOSE_OF)
            .bind(guest.to_string())
            .bind(keeping.map(GuestSessionDigest::as_str))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_run_out_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_RUN_OUT)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;
    use transactions::{PostgresTransactions, Transactions};

    use super::PostgresGuestSessions;
    use crate::postgres;
    use crate::sessions_suite::Workbench;

    struct OnPostgres {
        fixture: PostgresFixture,
        transactions: PostgresTransactions,
        sessions: PostgresGuestSessions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Sessions = PostgresGuestSessions;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool = fixture.create_schema("guests").await;
            postgres::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                transactions: PostgresTransactions::new(pool.clone()),
                sessions: PostgresGuestSessions::new(pool),
            }
        }

        fn sessions(&self) -> &Self::Sessions {
            &self.sessions
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::sessions_suite::sessions_conformance_tests!(OnPostgres);
}
