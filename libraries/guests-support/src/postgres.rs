use async_trait::async_trait;
use eventsourcing::Agent;
use sqlx::migrate::Migrator;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

use crate::{GuestAccessError, KnownGuestAccess, Subject, kept_as};

const TOLD: &str = "
    INSERT INTO guest_access (subject_kind, subject_id, guest_kind, guest_id, version, let_in)
    SELECT $1::text, $2::text, $3::text, $4::text, $5::bigint, $6::boolean
    WHERE NOT EXISTS (
        SELECT 1 FROM tombstones WHERE kind = 'guest-access:' || $1 AND id = $2
    )
    AND NOT EXISTS (
        SELECT 1 FROM guest_access_forgotten
        WHERE subject_kind = $1 AND subject_id = $2 AND guest_kind = $3 AND guest_id = $4
          AND forgotten_at > $7
    )
    ON CONFLICT (subject_kind, subject_id, guest_kind, guest_id) DO UPDATE
    SET version = excluded.version, let_in = excluded.let_in
    WHERE guest_access.version < excluded.version
";

const FORGET_LET_IN: &str = "DELETE FROM guest_access WHERE subject_kind = $1 AND subject_id = $2";

const LAY_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('guest-access:' || $1, $2, $3)
    ON CONFLICT DO NOTHING
";

const FORGET_GUEST: &str = "
    DELETE FROM guest_access
    WHERE subject_kind = $1 AND subject_id = $2 AND guest_kind = $3 AND guest_id = $4
";

const LAY_GUEST_TOMBSTONE: &str = "
    INSERT INTO guest_access_forgotten (subject_kind, subject_id, guest_kind, guest_id, forgotten_at)
    VALUES ($1, $2, $3, $4, $5)
    ON CONFLICT (subject_kind, subject_id, guest_kind, guest_id) DO UPDATE
    SET forgotten_at = excluded.forgotten_at
    WHERE guest_access_forgotten.forgotten_at < excluded.forgotten_at
";

const FORGET_OLD_GUEST_TOMBSTONES: &str = "
    DELETE FROM guest_access_forgotten
    WHERE (subject_kind, subject_id, guest_kind, guest_id) IN (
        SELECT subject_kind, subject_id, guest_kind, guest_id FROM guest_access_forgotten
        WHERE forgotten_at < $1
        ORDER BY forgotten_at, subject_kind, subject_id, guest_kind, guest_id
        LIMIT $2
    )
";

const LETS_IN: &str = "
    SELECT EXISTS (
        SELECT 1 FROM guest_access
        WHERE subject_kind = $1 AND subject_id = $2 AND guest_kind = $3 AND guest_id = $4 AND let_in
    )
";

const SUBJECTS_OF: &str = "
    SELECT subject_kind, subject_id FROM guest_access
    WHERE guest_kind = $1 AND guest_id = $2 AND let_in
    ORDER BY subject_kind, subject_id
";

const LEDGER: &str = "_sqlx_migrations_guest_access";

/// The tables of who was let in where, with a ledger of their own beside the feature's.
/// The tombstones' own migrations lay their table beside them.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// Who was let in to which subject, stored on Postgres in the feature's own database.
/// Updates are written in the listener's transaction and read on the feature's own pool.
pub struct PostgresGuestAccess {
    pool: PgPool,
}

impl PostgresGuestAccess {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn unreachable(failure: impl std::error::Error + Send + Sync + 'static) -> GuestAccessError {
    GuestAccessError::Backend(Box::new(failure))
}

/// Keeps whether a guest is let in to a subject, as of a version of the guest told at a time, unless a newer word
/// is kept, the subject is gone, or the word was told before the guest was forgotten there.
async fn told(
    transaction: &mut Transaction,
    guest: &Agent,
    subject: &Subject,
    version: u64,
    told_at: OffsetDateTime,
    let_in: bool,
) -> Result<(), GuestAccessError> {
    let (kind, id) = kept_as(guest).ok_or(GuestAccessError::NoGuest)?;
    sqlx::query(TOLD)
        .bind(&subject.kind)
        .bind(&subject.id)
        .bind(kind)
        .bind(id)
        .bind(i64::try_from(version).map_err(unreachable)?)
        .bind(let_in)
        .bind(clock::in_microseconds(told_at))
        .execute(postgres::connection(transaction).map_err(unreachable)?)
        .await
        .map_err(unreachable)?;

    Ok(())
}

#[async_trait]
impl KnownGuestAccess for PostgresGuestAccess {
    async fn let_in(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        told(transaction, guest, subject, version, told_at, true).await
    }

    async fn shut_out(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        told(transaction, guest, subject, version, told_at, false).await
    }

    async fn forget_guest(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        let (kind, id) = kept_as(guest).ok_or(GuestAccessError::NoGuest)?;
        sqlx::query(FORGET_GUEST)
            .bind(&subject.kind)
            .bind(&subject.id)
            .bind(kind)
            .bind(&id)
            .execute(postgres::connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        sqlx::query(LAY_GUEST_TOMBSTONE)
            .bind(&subject.kind)
            .bind(&subject.id)
            .bind(kind)
            .bind(&id)
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn subject_gone(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestAccessError> {
        sqlx::query(FORGET_LET_IN)
            .bind(&subject.kind)
            .bind(&subject.id)
            .execute(postgres::connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(&subject.kind)
            .bind(&subject.id)
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_guest_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, GuestAccessError> {
        Ok(sqlx::query(FORGET_OLD_GUEST_TOMBSTONES)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).map_err(unreachable)?)
            .execute(postgres::connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }

    async fn lets_in(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
    ) -> Result<bool, GuestAccessError> {
        let Some((kind, id)) = kept_as(guest) else {
            return Ok(false);
        };

        sqlx::query_scalar::<_, bool>(LETS_IN)
            .bind(&subject.kind)
            .bind(&subject.id)
            .bind(kind)
            .bind(id)
            .fetch_one(postgres::reader(within, &self.pool).map_err(unreachable)?)
            .await
            .map_err(unreachable)
    }

    async fn subjects_of(&self, guest: &Agent) -> Result<Vec<Subject>, GuestAccessError> {
        let Some((kind, id)) = kept_as(guest) else {
            return Ok(vec![]);
        };

        sqlx::query(SUBJECTS_OF)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(|row| {
                Ok(Subject {
                    kind: row.try_get("subject_kind").map_err(unreachable)?,
                    id: row.try_get("subject_id").map_err(unreachable)?,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;
    use transactions::{PostgresTransactions, Transactions};

    use tombstones::{PostgresTombstones, Tombstones};

    use super::*;
    use crate::suite::Workbench;

    struct OnPostgres {
        fixture: PostgresFixture,
        store: PostgresGuestAccess,
        tombstones: PostgresTombstones,
        transactions: PostgresTransactions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Store = PostgresGuestAccess;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool: PgPool = fixture.create_schema("guest_access").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            tombstones::postgres::migrations()
                .run(&pool)
                .await
                .expect("the tombstones should lay down beside it");

            Self {
                fixture,
                store: PostgresGuestAccess::new(pool.clone()),
                tombstones: PostgresTombstones::new(pool.clone()),
                transactions: PostgresTransactions::new(pool),
            }
        }

        fn store(&self) -> &Self::Store {
            &self.store
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::conformance_tests!(OnPostgres);
}
