use async_trait::async_trait;
use readings_core::{CatalogError, Contents, ProjectLink, ReadingCopyContents, ReadingCopyId};
use sqlx::{PgPool, Row};
use transactions::Transaction;
use transactions::postgres;

use crate::kept;

const KEEP: &str = "
    INSERT INTO reading_copy_contents (copy, project, contents)
    VALUES ($1, $2, $3)
    ON CONFLICT (copy) DO NOTHING
";

const CONTENTS_OF: &str = "SELECT project, contents FROM reading_copy_contents WHERE copy = $1";

const COPIES_OF: &str = "SELECT copy FROM reading_copy_contents WHERE project = $1 ORDER BY copy";

const FORGET: &str = "DELETE FROM reading_copy_contents WHERE copy = $1";

pub struct PostgresReadingCopyContents {
    pool: PgPool,
}

impl PostgresReadingCopyContents {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ReadingCopyContents for PostgresReadingCopyContents {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
        contents: &Contents,
    ) -> Result<(), CatalogError> {
        sqlx::query(KEEP)
            .bind(copy.to_string())
            .bind(contents.project.as_str())
            .bind(kept::contents::to_column(contents))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn contents_of(&self, copy: &ReadingCopyId) -> Result<Option<Contents>, CatalogError> {
        let Some(row) = sqlx::query(CONTENTS_OF)
            .bind(copy.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
        else {
            return Ok(None);
        };
        let project: String = row.try_get("project").map_err(CatalogError::backend)?;
        let contents: String = row.try_get("contents").map_err(CatalogError::backend)?;

        Ok(Some(kept::contents::read(&project, &contents)?))
    }

    async fn copies_of(&self, project: &ProjectLink) -> Result<Vec<ReadingCopyId>, CatalogError> {
        sqlx::query(COPIES_OF)
            .bind(project.as_str())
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

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET)
            .bind(copy.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}
