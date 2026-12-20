use async_trait::async_trait;
use readings_core::{
    CatalogError, ProjectLink, ReadingCopyCatalog, ReadingCopyId, ReadingCopySummary,
};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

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

fn moment_in(row: &SqliteRow, column: &str) -> Result<Option<OffsetDateTime>, CatalogError> {
    row.try_get::<Option<String>, _>(column)
        .map_err(CatalogError::backend)?
        .map(|written| {
            clock::text::read(&written)
                .ok_or_else(|| CatalogError::Backend(format!("{written} is not a moment").into()))
        })
        .transpose()
}

fn kept_in(row: &SqliteRow) -> Result<KeptReadingCopySummary, CatalogError> {
    Ok(KeptReadingCopySummary {
        copy: row.try_get("copy").map_err(CatalogError::backend)?,
        project: row.try_get("project").map_err(CatalogError::backend)?,
        name: row.try_get("name").map_err(CatalogError::backend)?,
        made_by_kind: row.try_get("made_by_kind").map_err(CatalogError::backend)?,
        made_by: row.try_get("made_by").map_err(CatalogError::backend)?,
        made_at: moment_in(row, "made_at")?
            .ok_or_else(|| CatalogError::Backend("a copy was made at no moment".into()))?,
        extent: row.try_get("extent").map_err(CatalogError::backend)?,
        extent_count: row.try_get("extent_count").map_err(CatalogError::backend)?,
        open_until: moment_in(row, "open_until")?,
        deleted_on: moment_in(row, "deleted_on")?,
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
            .bind(clock::text::to_text(summary.made_at))
            .bind(extent)
            .bind(extent_count)
            .bind(summary.times.open_until.map(clock::text::to_text))
            .bind(summary.times.deleted_on.map(clock::text::to_text))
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

    async fn due_for_deletion(
        &self,
        at: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<ReadingCopyId>, CatalogError> {
        sqlx::query(DUE_FOR_DELETION)
            .bind(clock::text::to_text(at))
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
