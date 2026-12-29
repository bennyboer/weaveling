use std::collections::HashMap;

use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::{CatalogError, KnownGuests};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;
use transactions::postgres;

const NAMED: &str = "
    INSERT INTO guest_names (guest, name, version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'guest' AND id = $1)
    ON CONFLICT (guest) DO UPDATE
    SET name = excluded.name, version = excluded.version
    WHERE guest_names.version < excluded.version
";

const FORGET: &str = "DELETE FROM guest_names WHERE guest = $1";

const NAMES_OF: &str = "
    SELECT guest, name FROM guest_names
    WHERE guest = ANY($1)
";

/// The names guests go by, kept beside the feedback.
pub struct PostgresKnownGuests {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresKnownGuests {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
    }
}

#[async_trait]
impl KnownGuests for PostgresKnownGuests {
    async fn keep_name(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(NAMED)
            .bind(guest.as_str())
            .bind(name)
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn names_of(&self, guests: &[GuestId]) -> Result<HashMap<GuestId, String>, CatalogError> {
        let asked: Vec<&str> = guests.iter().map(GuestId::as_str).collect();

        sqlx::query(NAMES_OF)
            .bind(asked)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let guest: String = row.try_get("guest").map_err(CatalogError::backend)?;
                let name: String = row.try_get("name").map_err(CatalogError::backend)?;

                Ok((GuestId::from(guest), name))
            })
            .collect()
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(
                transaction,
                crate::tombstone_kinds::GUEST,
                guest.as_str(),
                at,
            )
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(guest.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}
