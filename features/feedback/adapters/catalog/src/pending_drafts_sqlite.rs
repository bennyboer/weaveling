use std::str::FromStr;

use async_trait::async_trait;
use feedback_core::{CatalogError, FeedbackId, PendingDraft, PendingDraftCatalog, ReadingCopyLink};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::sqlite;

use crate::kept;

const KEEP: &str = "
    INSERT INTO pending_drafts (draft, reading_copy, about, visibility, comment, written_by_kind, written_by_id, written_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
    ON CONFLICT (draft) DO NOTHING
";

const FORGET: &str = "DELETE FROM pending_drafts WHERE draft = ?1";

const FOUND: &str = "
    SELECT draft, about, visibility, comment, written_by_kind, written_by_id, written_at FROM pending_drafts
    WHERE draft = ?1
";

const WAITING_ON: &str = "
    SELECT draft, about, visibility, comment, written_by_kind, written_by_id, written_at FROM pending_drafts
    WHERE reading_copy = ?1
    ORDER BY written_at, draft
";

const BEGUN_BEFORE: &str = "
    SELECT draft, about, visibility, comment, written_by_kind, written_by_id, written_at FROM pending_drafts
    WHERE written_at < ?1
    ORDER BY written_at, draft
    LIMIT ?2
";

/// The drafts waiting on a reading copy not heard of yet, kept beside the feedback.
pub struct SqlitePendingDraftCatalog {
    pool: SqlitePool,
}

impl SqlitePendingDraftCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn to_pending_draft(row: &SqliteRow) -> Result<PendingDraft, CatalogError> {
    let id: String = row.try_get("draft").map_err(CatalogError::backend)?;
    let about: String = row.try_get("about").map_err(CatalogError::backend)?;
    let visibility: String = row.try_get("visibility").map_err(CatalogError::backend)?;
    let comment: String = row.try_get("comment").map_err(CatalogError::backend)?;
    let written_by_kind: String = row
        .try_get("written_by_kind")
        .map_err(CatalogError::backend)?;
    let written_by_id: String = row
        .try_get("written_by_id")
        .map_err(CatalogError::backend)?;
    let written_at: i64 = row.try_get("written_at").map_err(CatalogError::backend)?;

    Ok(PendingDraft {
        id: FeedbackId::from_str(&id).map_err(CatalogError::backend)?,
        about: kept::feedback::to_about(&about)?,
        visibility: kept::feedback::to_visibility(&visibility)?,
        comment: kept::feedback::to_comment(&comment)?,
        written_by: kept::writers::read(&written_by_kind, &written_by_id)?,
        written_at: kept::moments::read(written_at)?,
    })
}

#[async_trait]
impl PendingDraftCatalog for SqlitePendingDraftCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        draft: &PendingDraft,
    ) -> Result<(), CatalogError> {
        let copy = draft
            .reading_copy()
            .ok_or(CatalogError::backend(kept::NoLongerReadable(
                "a pending draft on no reading copy",
            )))?;
        let (writer_kind, writer_id) = kept::writers::to_columns(&draft.written_by);
        sqlx::query(KEEP)
            .bind(draft.id.to_string())
            .bind(copy.as_str())
            .bind(kept::feedback::to_about_column(&draft.about))
            .bind(kept::feedback::to_visibility_column(draft.visibility))
            .bind(kept::feedback::to_comment_column(&draft.comment))
            .bind(writer_kind)
            .bind(writer_id)
            .bind(clock::in_microseconds(draft.written_at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        draft: &FeedbackId,
    ) -> Result<bool, CatalogError> {
        let forgotten = sqlx::query(FORGET)
            .bind(draft.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(forgotten.rows_affected() > 0)
    }

    async fn found(&self, draft: &FeedbackId) -> Result<Option<PendingDraft>, CatalogError> {
        sqlx::query(FOUND)
            .bind(draft.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .as_ref()
            .map(to_pending_draft)
            .transpose()
    }

    async fn waiting_on(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<Vec<PendingDraft>, CatalogError> {
        sqlx::query(WAITING_ON)
            .bind(copy.as_str())
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_pending_draft)
            .collect()
    }

    async fn begun_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<PendingDraft>, CatalogError> {
        sqlx::query(BEGUN_BEFORE)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_pending_draft)
            .collect()
    }
}
