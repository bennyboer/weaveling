use async_trait::async_trait;
use eventsourcing::Version;
use outline_support::{KnownOutlines, PostgresKnownOutlines};
use readings_core::{CatalogError, KnownWorks, OutlinedSection, ProjectLink, WorkOutline};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::kept;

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

const OUTLINE_OF: &str = "SELECT title, language FROM works WHERE project = $1";

/// The works' titles and languages in the `works` table, and their outlines kept with `outline-support`
/// in the same database.
pub struct PostgresKnownWorks {
    pool: PgPool,
    outlines: PostgresKnownOutlines,
}

impl PostgresKnownWorks {
    pub fn new(pool: PgPool) -> Self {
        Self {
            outlines: PostgresKnownOutlines::new(pool.clone()),
            pool,
        }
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
        self.outlines
            .remember(
                transaction,
                project.as_str(),
                &kept::works::to_outlined(sections),
                Version::of(version),
            )
            .await
            .map_err(CatalogError::backend)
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

        self.outlines
            .forget(transaction, project.as_str(), at)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn outline_of(&self, project: &ProjectLink) -> Result<Option<WorkOutline>, CatalogError> {
        let row = sqlx::query(OUTLINE_OF)
            .bind(project.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?;
        let sections = self
            .outlines
            .sections_of(None, project.as_str())
            .await
            .map_err(CatalogError::backend)?;
        if row.is_none() && sections.is_none() {
            return Ok(None);
        }
        let (title, language) = match row {
            Some(row) => (
                row.try_get::<Option<String>, _>("title")
                    .map_err(CatalogError::backend)?,
                row.try_get::<Option<String>, _>("language")
                    .map_err(CatalogError::backend)?,
            ),
            None => (None, None),
        };

        Ok(Some(WorkOutline {
            title: title.unwrap_or_default(),
            language,
            sections: sections.map(kept::works::from_outlined).unwrap_or_default(),
        }))
    }
}
