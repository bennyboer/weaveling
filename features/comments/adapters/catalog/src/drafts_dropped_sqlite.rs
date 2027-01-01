use async_trait::async_trait;
use comments_core::{CatalogError, ClosedReadingCopy, DraftsDropped, ReadingCopyLink};
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::sqlite;

use crate::kept;

const CLOSED_WITH_DRAFTS_LEFT: &str = "
    SELECT copies.copy, copies.open_until FROM known_reading_copies AS copies
    LEFT JOIN reading_copy_drafts_dropped AS dropped ON dropped.reading_copy = copies.copy
    WHERE copies.open_until IS NOT NULL AND copies.open_until <= ?1
      AND (dropped.closed_at IS NULL OR dropped.closed_at <> copies.open_until)
    ORDER BY copies.open_until, copies.copy
    LIMIT ?2
";

const MARK_DRAFTS_DROPPED: &str = "
    INSERT INTO reading_copy_drafts_dropped (reading_copy, closed_at)
    SELECT copy, ?2 FROM known_reading_copies WHERE copy = ?1
    ON CONFLICT (reading_copy) DO UPDATE SET closed_at = excluded.closed_at
";

const FORGET: &str = "DELETE FROM reading_copy_drafts_dropped WHERE reading_copy = ?1";

/// Which closed reading copies had their drafts dropped, on SQLite, beside `known_reading_copies`.
pub struct SqliteDraftsDropped {
    pool: SqlitePool,
}

impl SqliteDraftsDropped {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DraftsDropped for SqliteDraftsDropped {
    async fn closed_with_drafts_left(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<ClosedReadingCopy>, CatalogError> {
        sqlx::query(CLOSED_WITH_DRAFTS_LEFT)
            .bind(clock::in_microseconds(by))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let copy: String = row.try_get("copy").map_err(CatalogError::backend)?;
                let closed_at: i64 = row.try_get("open_until").map_err(CatalogError::backend)?;

                Ok(ClosedReadingCopy {
                    copy: ReadingCopyLink::from(copy),
                    closed_at: kept::moments::read(closed_at)?,
                })
            })
            .collect()
    }

    async fn mark_drafts_dropped(
        &self,
        transaction: &mut Transaction,
        closed: &ClosedReadingCopy,
    ) -> Result<(), CatalogError> {
        sqlx::query(MARK_DRAFTS_DROPPED)
            .bind(closed.copy.as_str())
            .bind(clock::in_microseconds(closed.closed_at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET)
            .bind(copy.as_str())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}

/// The drafts dropped on SQLite, beside the copies kept in the same database, as the suite asks for them.
#[cfg(test)]
pub(crate) struct SqliteBeside {
    drafts_dropped: SqliteDraftsDropped,
    copies: readings_support::SqliteKnownReadingCopies,
}

#[cfg(test)]
impl SqliteBeside {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self {
            drafts_dropped: SqliteDraftsDropped::new(pool.clone()),
            copies: readings_support::SqliteKnownReadingCopies::new(pool),
        }
    }
}

#[cfg(test)]
impl crate::drafts_dropped_suite::BesideTheCopies for SqliteBeside {
    fn drafts_dropped(&self) -> &dyn DraftsDropped {
        &self.drafts_dropped
    }

    fn copies(&self) -> &dyn readings_support::KnownReadingCopies {
        &self.copies
    }
}
