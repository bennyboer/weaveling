use async_trait::async_trait;
use clock::text;
use guests_core::{CatalogError, GuestId, GuestSession, GuestSessionDigest, GuestSessions};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite::connection;

use crate::kept;

const OPEN: &str = "
    INSERT INTO guest_sessions (digest, guest, begun_at, runs_until)
    VALUES (?1, ?2, ?3, ?4)
    ON CONFLICT (digest) DO UPDATE
    SET guest      = excluded.guest,
        begun_at   = excluded.begun_at,
        runs_until = excluded.runs_until
";

const FIND: &str = "SELECT guest, begun_at, runs_until FROM guest_sessions WHERE digest = ?1";

const END: &str = "DELETE FROM guest_sessions WHERE digest = ?1";

const EXTEND: &str =
    "UPDATE guest_sessions SET runs_until = ?2 WHERE digest = ?1 AND runs_until < ?2";

const END_THOSE_OF: &str = "DELETE FROM guest_sessions WHERE guest = ?1 AND digest IS NOT ?2";

const FORGET_RUN_OUT: &str = "
    DELETE FROM guest_sessions WHERE digest IN (
        SELECT digest FROM guest_sessions
        WHERE runs_until < ?1
        ORDER BY runs_until, digest
        LIMIT ?2
    )
";

/// The guests' sessions, on SQLite, by the digest of their tokens.
pub struct SqliteGuestSessions {
    pool: SqlitePool,
}

impl SqliteGuestSessions {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn moment(written: String) -> Result<OffsetDateTime, CatalogError> {
    text::read(&written).ok_or_else(|| kept::unreadable(format!("{written:?} is no moment")))
}

fn session_of(row: &SqliteRow) -> Result<GuestSession, CatalogError> {
    let guest: String = row.try_get("guest").map_err(CatalogError::backend)?;
    let begun_at = moment(row.try_get("begun_at").map_err(CatalogError::backend)?)?;
    let runs_until = moment(row.try_get("runs_until").map_err(CatalogError::backend)?)?;

    Ok(GuestSession {
        guest: guest
            .parse::<GuestId>()
            .map_err(|_| kept::unreadable(format!("{guest:?} is no guest")))?,
        begun: begun_at,
        until: runs_until,
    })
}

#[async_trait]
impl GuestSessions for SqliteGuestSessions {
    async fn open(
        &self,
        transaction: &mut Transaction,
        digest: &GuestSessionDigest,
        session: &GuestSession,
    ) -> Result<(), CatalogError> {
        sqlx::query(OPEN)
            .bind(digest.as_str())
            .bind(session.guest.to_string())
            .bind(text::written(session.begun))
            .bind(text::written(session.until))
            .execute(connection(transaction).map_err(CatalogError::backend)?)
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
            .map(session_of)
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
            .bind(text::written(until))
            .execute(connection(transaction).map_err(CatalogError::backend)?)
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
            .execute(connection(transaction).map_err(CatalogError::backend)?)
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
            .execute(connection(transaction).map_err(CatalogError::backend)?)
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
            .bind(text::written(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::SqliteFixture;
    use transacting::{SqliteTransactions, Transactions};

    use super::SqliteGuestSessions;
    use crate::sessions_suite::Workbench;
    use crate::sqlite;

    struct OnSqlite {
        fixture: SqliteFixture,
        transactions: SqliteTransactions,
        sessions: SqliteGuestSessions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Sessions = SqliteGuestSessions;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool = fixture.create_database("guests").await;
            sqlite::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                transactions: SqliteTransactions::new(pool.clone()),
                sessions: SqliteGuestSessions::new(pool),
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

    crate::sessions_suite::sessions_conformance_tests!(OnSqlite);
}
