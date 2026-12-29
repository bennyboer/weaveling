use std::error::Error;

use async_trait::async_trait;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};

use crate::{Admission, Throttles, ThrottlesError, Tries, TriesLimit};

const TRIES: &str = "SELECT counted, last FROM throttles WHERE guarded = $1 AND about = $2";

const FIRST: &str = "
    INSERT INTO throttles (guarded, about, counted, last)
    VALUES ($1, $2, $3, $4)
    ON CONFLICT (guarded, about) DO NOTHING
";

const NEXT: &str = "
    UPDATE throttles
    SET counted = $3, last = $4
    WHERE guarded = $1 AND about = $2 AND counted = $5 AND last = $6
";

const CLEAR: &str = "DELETE FROM throttles WHERE guarded = $1 AND about = $2";

const FORGET_OLD: &str = "
    DELETE FROM throttles WHERE (guarded, about) IN (
        SELECT guarded, about FROM throttles
        WHERE last < $1
        ORDER BY last, guarded, about
        LIMIT $2
    )
";

const LEDGER: &str = "_sqlx_migrations_throttles";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

pub struct PostgresThrottles {
    pool: PgPool,
}

impl PostgresThrottles {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Writes the tries that follow the ones counted, unless they say to wait. It reads them again and tries anew
    /// while another try is counted in between, so tries sent at once are each counted.
    async fn counted_next(
        &self,
        guarded: &str,
        about: &str,
        next_after: impl Fn(Option<Tries>) -> Result<Tries, Duration>,
    ) -> Result<Admission, ThrottlesError> {
        loop {
            let before = self.tries(guarded, about).await?;
            let next = match next_after(before) {
                Ok(next) => next,
                Err(wait) => return Ok(Admission::Wait(wait)),
            };
            let counted = i32::try_from(next.counted).map_err(unreachable)?;
            let counted_before = before
                .map(|before| i32::try_from(before.counted))
                .transpose()
                .map_err(unreachable)?;
            let written = transactions::postgres::retried(|| {
                match (before, counted_before) {
                    (Some(before), Some(counted_before)) => sqlx::query(NEXT)
                        .bind(guarded)
                        .bind(about)
                        .bind(counted)
                        .bind(clock::in_microseconds(next.last))
                        .bind(counted_before)
                        .bind(clock::in_microseconds(before.last)),
                    _ => sqlx::query(FIRST)
                        .bind(guarded)
                        .bind(about)
                        .bind(counted)
                        .bind(clock::in_microseconds(next.last)),
                }
                .execute(&self.pool)
            })
            .await
            .map_err(unreachable)?;

            if written.rows_affected() == 1 {
                return Ok(Admission::Admitted);
            }
        }
    }
}

fn unreachable(failure: impl Error + Send + Sync + 'static) -> ThrottlesError {
    ThrottlesError::Backend(Box::new(failure))
}

fn to_tries(row: &PgRow) -> Result<Tries, ThrottlesError> {
    let counted: i32 = row.try_get("counted").map_err(unreachable)?;
    let last: i64 = row.try_get("last").map_err(unreachable)?;
    let last = clock::from_microseconds(last).ok_or_else(|| {
        ThrottlesError::Backend(format!("last holds {last}, which is no time").into())
    })?;

    Ok(Tries {
        counted: u32::try_from(counted).map_err(unreachable)?,
        last,
    })
}

#[async_trait]
impl Throttles for PostgresThrottles {
    async fn tries(&self, guarded: &str, about: &str) -> Result<Option<Tries>, ThrottlesError> {
        sqlx::query(TRIES)
            .bind(guarded)
            .bind(about)
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?
            .as_ref()
            .map(to_tries)
            .transpose()
    }

    async fn admit(
        &self,
        guarded: &str,
        about: &str,
        rule: TriesLimit,
        at: OffsetDateTime,
    ) -> Result<Admission, ThrottlesError> {
        self.counted_next(guarded, about, |before| Tries::admitted(before, rule, at))
            .await
    }

    async fn count_try(
        &self,
        guarded: &str,
        about: &str,
        at: OffsetDateTime,
    ) -> Result<(), ThrottlesError> {
        self.counted_next(guarded, about, |before| Ok(Tries::counted(before, at)))
            .await?;

        Ok(())
    }

    async fn clear(&self, guarded: &str, about: &str) -> Result<(), ThrottlesError> {
        transactions::postgres::retried(|| {
            sqlx::query(CLEAR)
                .bind(guarded)
                .bind(about)
                .execute(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_tried_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ThrottlesError> {
        Ok(sqlx::query(FORGET_OLD)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).map_err(unreachable)?)
            .execute(&self.pool)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }
}

#[cfg(test)]
mod ledger_tests {
    use super::*;

    #[test]
    fn the_throttles_keep_a_ledger_of_their_own() {
        // expect: the ledger is the throttles' own, not the default one
        assert_eq!(migrations().table_name, LEDGER);
        assert_ne!(
            migrations().table_name,
            Migrator::DEFAULT.table_name,
            "every feature lays the throttles down beside a 0001 of its own"
        );
    }
}
