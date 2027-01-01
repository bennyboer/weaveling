use async_trait::async_trait;
use comments_core::{CatalogError, KnownOutlines, OutlinedSection, ProjectLink};
use sqlx::{Row, SqlitePool};
use transactions::Transaction;
use transactions::sqlite;

use crate::outlines_written::WrittenSection;

const KEPT: &str = "
    INSERT INTO outlines (project, sections, version)
    VALUES (?1, ?2, ?3)
    ON CONFLICT (project) DO UPDATE
    SET sections = excluded.sections, version = excluded.version
    WHERE outlines.version < excluded.version
";

const OUTLINE_OF: &str = "SELECT sections FROM outlines WHERE project = ?1";

/// Each work's sections, kept beside the comments.
pub struct SqliteKnownOutlines {
    pool: SqlitePool,
}

impl SqliteKnownOutlines {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl KnownOutlines for SqliteKnownOutlines {
    async fn keep_outline(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        sections: &[OutlinedSection],
        version: u64,
    ) -> Result<(), CatalogError> {
        let written = serde_json::to_string(&crate::outlines_written::written(sections))
            .map_err(CatalogError::backend)?;
        sqlx::query(KEPT)
            .bind(project.as_str())
            .bind(written)
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn outline_of(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<OutlinedSection>, CatalogError> {
        let Some(row) = sqlx::query(OUTLINE_OF)
            .bind(project.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
        else {
            return Ok(Vec::new());
        };
        let sections: String = row.try_get("sections").map_err(CatalogError::backend)?;
        let written: Vec<WrittenSection> =
            serde_json::from_str(&sections).map_err(CatalogError::backend)?;

        Ok(crate::outlines_written::read(written))
    }
}
