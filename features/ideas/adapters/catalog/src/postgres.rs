use async_trait::async_trait;
use eventsourcing::Version;
use ideas_core::{CatalogError, IdeaCatalog, IdeaId, IdeaSummary, IdeaTitle, ProjectLink};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;
use transactions::postgres;

const REMEMBER: &str = "
    INSERT INTO idea_summaries (idea, version, project, title)
    SELECT $1, $2, $3, $4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'idea' AND id = $1)
    ON CONFLICT (idea) DO UPDATE
    SET version = EXCLUDED.version,
        project = EXCLUDED.project,
        title   = EXCLUDED.title
    WHERE idea_summaries.version < EXCLUDED.version
";

const FORGET: &str = "DELETE FROM idea_summaries WHERE idea = $1";

const IN_PROJECT_AFTER: &str = "
    SELECT idea, version, project, title
    FROM idea_summaries
    WHERE project = $1 AND idea > $2
    ORDER BY idea
    LIMIT $3
";

const COUNT_IN_PROJECT: &str = "SELECT count(*) FROM idea_summaries WHERE project = $1";

const IN_PROJECT: &str = "
    SELECT idea, version, project, title
    FROM idea_summaries
    WHERE project = $1
    ORDER BY idea DESC
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

pub struct PostgresIdeaCatalog {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresIdeaCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
    }
}

fn to_summary(row: &PgRow) -> Result<IdeaSummary, CatalogError> {
    let idea: String = row.try_get("idea").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let title: String = row.try_get("title").map_err(CatalogError::backend)?;

    Ok(IdeaSummary {
        id: idea.parse().map_err(CatalogError::backend)?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        project: ProjectLink::from(project.as_str()),
        title: IdeaTitle::new(&title).map_err(CatalogError::backend)?,
    })
}

#[async_trait]
impl IdeaCatalog for PostgresIdeaCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &IdeaSummary,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(summary.version.count() as i64)
            .bind(summary.project.to_string())
            .bind(summary.title.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &IdeaId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, &id.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(id.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<IdeaId>,
        at_most: usize,
    ) -> Result<Vec<IdeaSummary>, CatalogError> {
        let found = sqlx::query(IN_PROJECT_AFTER)
            .bind(project.to_string())
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<IdeaSummary>, CatalogError> {
        let found = sqlx::query(IN_PROJECT)
            .bind(project.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn count_in_project(&self, project: &ProjectLink) -> Result<usize, CatalogError> {
        let held: i64 = sqlx::query_scalar(COUNT_IN_PROJECT)
            .bind(project.to_string())
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        usize::try_from(held).map_err(CatalogError::backend)
    }
}
