use std::collections::HashMap;

use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::{CatalogError, GuestNameCatalog};
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;

use crate::kept;

const NAMED: &str = "
    INSERT INTO guest_names (guest, name, version)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (SELECT 1 FROM guest_name_tombstones WHERE guest = ?1)
    ON CONFLICT (guest) DO UPDATE
    SET name = excluded.name, version = excluded.version
    WHERE guest_names.version < excluded.version
";

const FORGET: &str = "DELETE FROM guest_names WHERE guest = ?1";

const LAY_TOMBSTONE: &str =
    "INSERT INTO guest_name_tombstones (guest, laid_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM guest_name_tombstones WHERE guest IN (
        SELECT guest FROM guest_name_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, guest
        LIMIT ?2
    )
";

const NAMES_OF: &str = "
    SELECT guest, name FROM guest_names
    WHERE guest IN (SELECT value FROM json_each(?1))
";

/// The names guests go by, kept beside the feedback.
pub struct SqliteGuestNameCatalog {
    pool: SqlitePool,
}

impl SqliteGuestNameCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GuestNameCatalog for SqliteGuestNameCatalog {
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
            .execute(transacting::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn names_of(&self, guests: &[GuestId]) -> Result<HashMap<GuestId, String>, CatalogError> {
        let asked: Vec<&str> = guests.iter().map(GuestId::as_str).collect();

        sqlx::query(NAMES_OF)
            .bind(serde_json::to_string(&asked).expect("guests are plain data"))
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
        sqlx::query(LAY_TOMBSTONE)
            .bind(guest.as_str())
            .bind(kept::moments::written(at))
            .execute(transacting::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(guest.as_str())
            .execute(transacting::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(kept::moments::written(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(transacting::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}
