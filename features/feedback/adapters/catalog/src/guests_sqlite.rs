use std::collections::HashMap;

use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::{CatalogError, GuestCatalog, JoinedGuest, Subject};
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite::connection;

use crate::kept::{in_microseconds, subject_columns, subject_from_columns};
use crate::sqlite::unreachable;

const JOINED: &str = "
    INSERT INTO guests (guest, subject_kind, subject_id, name, version)
    SELECT ?1, ?2, ?3, ?4, ?5
    WHERE NOT EXISTS (
        SELECT 1 FROM guest_subject_tombstones WHERE subject_kind = ?2 AND subject_id = ?3
    )
    ON CONFLICT (guest) DO UPDATE
    SET subject_kind = COALESCE(guests.subject_kind, excluded.subject_kind),
        subject_id = COALESCE(guests.subject_id, excluded.subject_id),
        name = CASE WHEN guests.version < excluded.version THEN excluded.name ELSE guests.name END,
        version = MAX(guests.version, excluded.version)
";

const RENAMED: &str = "
    INSERT INTO guests (guest, subject_kind, subject_id, name, version)
    VALUES (?1, NULL, NULL, ?2, ?3)
    ON CONFLICT (guest) DO UPDATE
    SET name = excluded.name, version = excluded.version
    WHERE guests.version < excluded.version
";

const FORGET_GUESTS_OF: &str = "DELETE FROM guests WHERE subject_kind = ?1 AND subject_id = ?2";

const LAY_TOMBSTONE: &str = "
    INSERT INTO guest_subject_tombstones (subject_kind, subject_id, laid_at) VALUES (?1, ?2, ?3)
    ON CONFLICT DO NOTHING
";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM guest_subject_tombstones WHERE (subject_kind, subject_id) IN (
        SELECT subject_kind, subject_id FROM guest_subject_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, subject_kind, subject_id
        LIMIT ?2
    )
";

const GUESTS: &str = "
    SELECT guest, subject_kind, subject_id, name FROM guests
    WHERE guest IN (SELECT value FROM json_each(?1)) AND subject_kind IS NOT NULL
";

/// The guests who joined a subject, kept beside the feedback.
pub struct SqliteGuestCatalog {
    pool: SqlitePool,
}

impl SqliteGuestCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn a_version(version: u64) -> Result<i64, CatalogError> {
    i64::try_from(version).map_err(unreachable)
}

#[async_trait]
impl GuestCatalog for SqliteGuestCatalog {
    async fn joined(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        joined: &JoinedGuest,
        version: u64,
    ) -> Result<(), CatalogError> {
        let (kind, id) = subject_columns(&joined.subject);
        sqlx::query(JOINED)
            .bind(guest.as_str())
            .bind(kind)
            .bind(id)
            .bind(&joined.name)
            .bind(a_version(version)?)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn renamed(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(RENAMED)
            .bind(guest.as_str())
            .bind(name)
            .bind(a_version(version)?)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn subject_gone(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let (kind, id) = subject_columns(subject);
        sqlx::query(FORGET_GUESTS_OF)
            .bind(&kind)
            .bind(&id)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(&kind)
            .bind(&id)
            .bind(in_microseconds(at))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }

    async fn guests(
        &self,
        guests: &[GuestId],
    ) -> Result<HashMap<GuestId, JoinedGuest>, CatalogError> {
        let asked: Vec<&str> = guests.iter().map(GuestId::as_str).collect();

        sqlx::query(GUESTS)
            .bind(serde_json::to_string(&asked).expect("guests are plain data"))
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(|row| {
                let guest: String = row.try_get("guest").map_err(unreachable)?;
                let kind: String = row.try_get("subject_kind").map_err(unreachable)?;
                let id: String = row.try_get("subject_id").map_err(unreachable)?;
                let name: String = row.try_get("name").map_err(unreachable)?;

                Ok((
                    GuestId::from(guest),
                    JoinedGuest {
                        subject: subject_from_columns(&kind, &id)?,
                        name,
                    },
                ))
            })
            .collect()
    }
}
