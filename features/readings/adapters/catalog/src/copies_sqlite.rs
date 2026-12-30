use async_trait::async_trait;
use eventsourcing::AccountId;
use readings_core::{
    CatalogError, ProjectLink, ReadingCopyCatalog, ReadingCopyId, ReadingCopySummary,
};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::sqlite;

use crate::kept;
use crate::kept::copies::KeptReadingCopySummary;

const REMEMBER: &str = "
    INSERT INTO reading_copies
        (copy, project, name, made_by_kind, made_by, made_at, extent, extent_count, open_until, deleted_on)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
    ON CONFLICT (copy) DO UPDATE SET
        project = excluded.project,
        name = excluded.name,
        made_by_kind = excluded.made_by_kind,
        made_by = excluded.made_by,
        made_at = excluded.made_at,
        extent = excluded.extent,
        extent_count = excluded.extent_count,
        open_until = excluded.open_until,
        deleted_on = excluded.deleted_on
";

const FORGET: &str = "DELETE FROM reading_copies WHERE copy = ?1";

const COPIES_OF: &str = "
    SELECT copy, project, name, made_by_kind, made_by, made_at, extent, extent_count, open_until, deleted_on
    FROM reading_copies
    WHERE project = ?1
    ORDER BY made_at DESC, copy DESC
";

const IDS_AFTER: &str = "SELECT copy FROM reading_copies WHERE copy > ?1 ORDER BY copy LIMIT ?2";

const COUNT: &str = "SELECT count(*) FROM reading_copies";

const MADE_BY: &str =
    "SELECT copy FROM reading_copies WHERE made_by_kind = 'account' AND made_by = ?1";

const DUE_FOR_DELETION: &str = "
    SELECT copy FROM reading_copies
    WHERE deleted_on <= ?1
    ORDER BY deleted_on, copy
    LIMIT ?2
";

pub struct SqliteReadingCopyCatalog {
    pool: SqlitePool,
}

impl SqliteReadingCopyCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn kept_in(row: &SqliteRow) -> Result<KeptReadingCopySummary, CatalogError> {
    Ok(KeptReadingCopySummary {
        copy: row.try_get("copy").map_err(CatalogError::backend)?,
        project: row.try_get("project").map_err(CatalogError::backend)?,
        name: row.try_get("name").map_err(CatalogError::backend)?,
        made_by_kind: row.try_get("made_by_kind").map_err(CatalogError::backend)?,
        made_by: row.try_get("made_by").map_err(CatalogError::backend)?,
        made_at: row.try_get("made_at").map_err(CatalogError::backend)?,
        extent: row.try_get("extent").map_err(CatalogError::backend)?,
        extent_count: row.try_get("extent_count").map_err(CatalogError::backend)?,
        open_until: row.try_get("open_until").map_err(CatalogError::backend)?,
        deleted_on: row.try_get("deleted_on").map_err(CatalogError::backend)?,
    })
}

#[async_trait]
impl ReadingCopyCatalog for SqliteReadingCopyCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &ReadingCopySummary,
    ) -> Result<(), CatalogError> {
        let (made_by_kind, made_by) = kept::copies::to_maker_columns(&summary.made_by);
        let (extent, extent_count) = kept::copies::to_extent_columns(summary.extent);
        sqlx::query(REMEMBER)
            .bind(summary.copy.to_string())
            .bind(summary.project.as_str())
            .bind(summary.name.to_string())
            .bind(made_by_kind)
            .bind(made_by)
            .bind(clock::in_microseconds(summary.made_at))
            .bind(extent)
            .bind(extent_count)
            .bind(summary.times.open_until.map(clock::in_microseconds))
            .bind(summary.times.deleted_on.map(clock::in_microseconds))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET)
            .bind(copy.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn copies_of(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<ReadingCopySummary>, CatalogError> {
        sqlx::query(COPIES_OF)
            .bind(project.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| kept_in(row)?.summary())
            .collect()
    }

    async fn ids_after(
        &self,
        after: Option<ReadingCopyId>,
        at_most: usize,
    ) -> Result<Vec<ReadingCopyId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|reading_copy| {
                reading_copy
                    .parse::<ReadingCopyId>()
                    .map_err(|why| CatalogError::Backend(why.to_string().into()))
            })
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }

    async fn made_by(&self, account: &AccountId) -> Result<Vec<ReadingCopyId>, CatalogError> {
        sqlx::query(MADE_BY)
            .bind(account.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let copy: String = row.try_get("copy").map_err(CatalogError::backend)?;

                copy.parse::<ReadingCopyId>()
                    .map_err(|why| CatalogError::Backend(why.to_string().into()))
            })
            .collect()
    }

    async fn due_for_deletion(
        &self,
        at: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<ReadingCopyId>, CatalogError> {
        sqlx::query(DUE_FOR_DELETION)
            .bind(clock::in_microseconds(at))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let copy: String = row.try_get("copy").map_err(CatalogError::backend)?;

                copy.parse::<ReadingCopyId>()
                    .map_err(|why| CatalogError::Backend(why.to_string().into()))
            })
            .collect()
    }
}
