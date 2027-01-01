use async_trait::async_trait;
use readings_core::{CatalogError, KnownWorks, OutlinedSection, ProjectLink, WorkOutline};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::kept;

const KEEP_OUTLINE: &str = "
    INSERT INTO works (project, sections, outline_version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'work' AND id = $1)
    ON CONFLICT (project) DO UPDATE
    SET sections = excluded.sections, outline_version = excluded.outline_version
    WHERE works.outline_version IS NULL OR works.outline_version < excluded.outline_version
";

const KEEP_TITLE: &str = "
    INSERT INTO works (project, title, title_version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'work' AND id = $1)
    ON CONFLICT (project) DO UPDATE
    SET title = excluded.title, title_version = excluded.title_version
    WHERE works.title_version IS NULL OR works.title_version < excluded.title_version
";

const KEEP_LANGUAGE: &str = "
    INSERT INTO works (project, language, language_version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'work' AND id = $1)
    ON CONFLICT (project) DO UPDATE
    SET language = excluded.language, language_version = excluded.language_version
    WHERE works.language_version IS NULL OR works.language_version < excluded.language_version
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('work', $1, $2)
    ON CONFLICT DO NOTHING
";

const FORGET: &str = "DELETE FROM works WHERE project = $1";

const OUTLINE_OF: &str = "SELECT title, language, sections FROM works WHERE project = $1";

pub struct PostgresKnownWorks {
    pool: PgPool,
}

impl PostgresKnownWorks {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl KnownWorks for PostgresKnownWorks {
    async fn keep_outline(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        sections: &[OutlinedSection],
        version: u64,
    ) -> Result<bool, CatalogError> {
        let kept = sqlx::query(KEEP_OUTLINE)
            .bind(project.as_str())
            .bind(kept::works::to_column(sections))
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(
                transactions::postgres::connection(transaction).map_err(CatalogError::backend)?,
            )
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
            .execute(
                transactions::postgres::connection(transaction).map_err(CatalogError::backend)?,
            )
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
            .execute(
                transactions::postgres::connection(transaction).map_err(CatalogError::backend)?,
            )
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.rows_affected() > 0)
    }

    async fn forget_work(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_TOMBSTONE)
            .bind(project.as_str())
            .bind(clock::in_microseconds(at))
            .execute(
                transactions::postgres::connection(transaction).map_err(CatalogError::backend)?,
            )
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(project.as_str())
            .execute(
                transactions::postgres::connection(transaction).map_err(CatalogError::backend)?,
            )
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn outline_of(&self, project: &ProjectLink) -> Result<Option<WorkOutline>, CatalogError> {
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

        Ok(Some(WorkOutline {
            title: title.unwrap_or_default(),
            language,
            sections: sections
                .as_deref()
                .map(kept::works::read)
                .transpose()?
                .unwrap_or_default(),
        }))
    }
}
