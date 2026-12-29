use async_trait::async_trait;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;

use crate::{ChoreLeases, ChoreLeasesError, Lease};

const TAKE: &str = "
    INSERT INTO chore_leases (lease, held_until) VALUES ($1, $3)
    ON CONFLICT (lease) DO UPDATE SET held_until = excluded.held_until
    WHERE chore_leases.held_until <= $2
    RETURNING held_until
";

const HELD_UNTIL: &str = "SELECT held_until FROM chore_leases WHERE lease = $1";

const HAND_BACK: &str = "DELETE FROM chore_leases WHERE lease = $1";

const LEDGER: &str = "_sqlx_migrations_chores";

/// The table of the chore leases, with a ledger of its own beside the feature's.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// The chore leases, stored on PostgreSQL in the database whose chores they are.
/// Each lease is taken in one statement of its own, so two instances never both take it.
/// A statement that lost the race to another instance is run again, and then finds the lease held.
pub struct PostgresChoreLeases {
    pool: PgPool,
}

impl PostgresChoreLeases {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ChoreLeases for PostgresChoreLeases {
    async fn take(
        &self,
        lease: &str,
        now: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Lease, ChoreLeasesError> {
        let taken: Option<i64> = transactions::postgres::retried(|| {
            sqlx::query_scalar(TAKE)
                .bind(lease)
                .bind(clock::in_microseconds(now))
                .bind(clock::in_microseconds(until))
                .fetch_optional(&self.pool)
        })
        .await
        .map_err(ChoreLeasesError::backend)?;
        if taken.is_some() {
            return Ok(Lease::Taken);
        }
        let held_until: Option<i64> = transactions::postgres::retried(|| {
            sqlx::query_scalar(HELD_UNTIL)
                .bind(lease)
                .fetch_optional(&self.pool)
        })
        .await
        .map_err(ChoreLeasesError::backend)?;

        crate::held_until(held_until, now)
    }

    async fn hand_back(&self, lease: &str) -> Result<bool, ChoreLeasesError> {
        let handed_back = transactions::postgres::retried(|| {
            sqlx::query(HAND_BACK).bind(lease).execute(&self.pool)
        })
        .await
        .map_err(ChoreLeasesError::backend)?;

        Ok(handed_back.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;

    use super::*;
    use crate::suite::Workbench;

    struct OnPostgres {
        fixture: PostgresFixture,
        leases: PostgresChoreLeases,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Leases = PostgresChoreLeases;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool: PgPool = fixture.create_schema("chores").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                leases: PostgresChoreLeases::new(pool),
            }
        }

        fn leases(&self) -> &Self::Leases {
            &self.leases
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::conformance_tests!(OnPostgres);
}
