use std::collections::HashMap;

use async_trait::async_trait;
use feedback_core::{
    CatalogError, KnownReadingCopy, ProjectLink, ReadingCopyCatalog, ReadingCopyLink,
};
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;

use crate::kept;

const KEEP: &str = "
    INSERT INTO reading_copies_heard (reading_copy, project, open_until, version)
    SELECT ?1, ?2, ?3, ?4
    WHERE NOT EXISTS (SELECT 1 FROM reading_copy_tombstones WHERE reading_copy = ?1)
    ON CONFLICT (reading_copy) DO UPDATE
    SET project = excluded.project, open_until = excluded.open_until, version = excluded.version,
        drafts_dropped = 0
    WHERE reading_copies_heard.version < excluded.version
";

const LAY_TOMBSTONE: &str = "INSERT INTO reading_copy_tombstones (reading_copy, laid_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING";

const FORGET: &str = "DELETE FROM reading_copies_heard WHERE reading_copy = ?1";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM reading_copy_tombstones WHERE reading_copy IN (
        SELECT reading_copy FROM reading_copy_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, reading_copy
        LIMIT ?2
    )
";

const CLOSED_WITH_DRAFTS_LEFT: &str = "
    SELECT reading_copy FROM reading_copies_heard
    WHERE open_until IS NOT NULL AND open_until <= ?1 AND NOT drafts_dropped
    ORDER BY open_until, reading_copy
    LIMIT ?2
";

const DRAFTS_DROPPED: &str =
    "UPDATE reading_copies_heard SET drafts_dropped = 1 WHERE reading_copy = ?1";

const IS_DELETED: &str = "SELECT 1 FROM reading_copy_tombstones WHERE reading_copy = $1";

const KNOWN: &str = "SELECT reading_copy, project, open_until FROM reading_copies_heard WHERE reading_copy IN (SELECT value FROM json_each(?1))";

pub struct SqliteReadingCopyCatalog {
    pool: SqlitePool,
}

impl SqliteReadingCopyCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ReadingCopyCatalog for SqliteReadingCopyCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        known: &KnownReadingCopy,
        version: u64,
    ) -> Result<bool, CatalogError> {
        let kept = sqlx::query(KEEP)
            .bind(copy.as_str())
            .bind(known.project.as_str())
            .bind(known.open_until.map(kept::moments::written))
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(transacting::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.rows_affected() > 0)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_TOMBSTONE)
            .bind(copy.as_str())
            .bind(kept::moments::written(at))
            .execute(transacting::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(copy.as_str())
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

    async fn closed_with_drafts_left(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<ReadingCopyLink>, CatalogError> {
        sqlx::query(CLOSED_WITH_DRAFTS_LEFT)
            .bind(kept::moments::written(by))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let copy: String = row.try_get("reading_copy").map_err(CatalogError::backend)?;

                Ok(ReadingCopyLink::from(copy))
            })
            .collect()
    }

    async fn mark_drafts_dropped(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        sqlx::query(DRAFTS_DROPPED)
            .bind(copy.as_str())
            .execute(transacting::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn is_deleted(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<bool, CatalogError> {
        let laid = sqlx::query(IS_DELETED)
            .bind(copy.as_str())
            .fetch_optional(
                transacting::sqlite::connection(transaction).map_err(CatalogError::backend)?,
            )
            .await
            .map_err(CatalogError::backend)?;

        Ok(laid.is_some())
    }

    async fn known(
        &self,
        copies: &[ReadingCopyLink],
    ) -> Result<HashMap<ReadingCopyLink, KnownReadingCopy>, CatalogError> {
        let asked: Vec<&str> = copies.iter().map(ReadingCopyLink::as_str).collect();
        let asked = serde_json::to_string(&asked).expect("reading copies are plain data");

        sqlx::query(KNOWN)
            .bind(asked)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let copy: String = row.try_get("reading_copy").map_err(CatalogError::backend)?;
                let project: String = row.try_get("project").map_err(CatalogError::backend)?;
                let open_until: Option<i64> =
                    row.try_get("open_until").map_err(CatalogError::backend)?;

                Ok((
                    ReadingCopyLink::from(copy),
                    KnownReadingCopy {
                        project: ProjectLink::from(project),
                        open_until: open_until.map(kept::moments::read).transpose()?,
                    },
                ))
            })
            .collect()
    }
}
