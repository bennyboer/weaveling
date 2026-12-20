use async_trait::async_trait;
use readings_core::{BookOutline, CatalogError, OutlineCatalog, OutlinedSection, ProjectLink};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transacting::Transaction;

use crate::kept;
use crate::postgres;

const KEEP_OUTLINE: &str = "
    INSERT INTO books (project, sections, outline_version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM book_tombstones WHERE project = $1)
    ON CONFLICT (project) DO UPDATE
    SET sections = excluded.sections, outline_version = excluded.outline_version
    WHERE books.outline_version IS NULL OR books.outline_version < excluded.outline_version
";

const KEEP_TITLE: &str = "
    INSERT INTO books (project, title, title_version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM book_tombstones WHERE project = $1)
    ON CONFLICT (project) DO UPDATE
    SET title = excluded.title, title_version = excluded.title_version
    WHERE books.title_version IS NULL OR books.title_version < excluded.title_version
";

const KEEP_LANGUAGE: &str = "
    INSERT INTO books (project, language, language_version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM book_tombstones WHERE project = $1)
    ON CONFLICT (project) DO UPDATE
    SET language = excluded.language, language_version = excluded.language_version
    WHERE books.language_version IS NULL OR books.language_version < excluded.language_version
";

const LAY_TOMBSTONE: &str =
    "INSERT INTO book_tombstones (project, laid_at) VALUES ($1, $2) ON CONFLICT DO NOTHING";

const FORGET: &str = "DELETE FROM books WHERE project = $1";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM book_tombstones WHERE project IN (
        SELECT project FROM book_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, project
        LIMIT $2
    )
";

const OUTLINE_OF: &str = "SELECT title, language, sections FROM books WHERE project = $1";

pub struct PostgresOutlineCatalog {
    pool: PgPool,
}

impl PostgresOutlineCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl OutlineCatalog for PostgresOutlineCatalog {
    async fn keep_outline(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        sections: &[OutlinedSection],
        version: u64,
    ) -> Result<bool, CatalogError> {
        let kept = sqlx::query(KEEP_OUTLINE)
            .bind(project.as_str())
            .bind(kept::books::to_column(sections))
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(transacting::postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.rows_affected() > 0)
    }

    async fn keep_title(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        title: &str,
        version: u64,
    ) -> Result<bool, CatalogError> {
        let kept = sqlx::query(KEEP_TITLE)
            .bind(project.as_str())
            .bind(title)
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(transacting::postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.rows_affected() > 0)
    }

    async fn keep_language(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        language: Option<&str>,
        version: u64,
    ) -> Result<bool, CatalogError> {
        let kept = sqlx::query(KEEP_LANGUAGE)
            .bind(project.as_str())
            .bind(language)
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(transacting::postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.rows_affected() > 0)
    }

    async fn forget_book(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_TOMBSTONE)
            .bind(project.as_str())
            .bind(postgres::in_microseconds(at))
            .execute(transacting::postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(project.as_str())
            .execute(transacting::postgres::connection(transaction).map_err(CatalogError::backend)?)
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
            .bind(postgres::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(transacting::postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn outline_of(&self, project: &ProjectLink) -> Result<Option<BookOutline>, CatalogError> {
        let Some(row) = sqlx::query(OUTLINE_OF)
            .bind(project.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
        else {
            return Ok(None);
        };
        let title: Option<String> = row.try_get("title").map_err(CatalogError::backend)?;
        let language: Option<String> = row.try_get("language").map_err(CatalogError::backend)?;
        let sections: Option<String> = row.try_get("sections").map_err(CatalogError::backend)?;

        Ok(Some(BookOutline {
            title: title.unwrap_or_default(),
            language,
            sections: sections
                .as_deref()
                .map(kept::books::read)
                .transpose()?
                .unwrap_or_default(),
        }))
    }
}
