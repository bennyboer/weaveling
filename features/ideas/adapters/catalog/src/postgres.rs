use async_trait::async_trait;
use eventsourcing::Version;
use ideas_core::{
    CatalogError, IdeaCatalog, IdeaId, IdeaSummary, IdeaTitle, InTheTrash, ProjectLink,
};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;
use transactions::postgres;

const REMEMBER: &str = "
    INSERT INTO idea_summaries (idea, version, project, title, in_the_trash)
    SELECT $1, $2, $3, $4, $5
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'idea' AND id = $1)
    ON CONFLICT (idea) DO UPDATE
    SET version      = EXCLUDED.version,
        project      = EXCLUDED.project,
        title        = EXCLUDED.title,
        in_the_trash = EXCLUDED.in_the_trash
    WHERE idea_summaries.version <= EXCLUDED.version
";

const FORGET: &str = "DELETE FROM idea_summaries WHERE idea = $1";

const IDS_AFTER: &str = "SELECT idea FROM idea_summaries WHERE idea > $1 ORDER BY idea LIMIT $2";

const COUNT: &str = "SELECT count(*) FROM idea_summaries";

const IN_PROJECT_AFTER: &str = "
    SELECT idea, version, project, title, in_the_trash
    FROM idea_summaries
    WHERE project = $1 AND idea > $2 AND ($4 OR NOT in_the_trash)
    ORDER BY idea
    LIMIT $3
";

const COUNT_IN_PROJECT: &str =
    "SELECT count(*) FROM idea_summaries WHERE project = $1 AND ($2 OR NOT in_the_trash)";

const IN_PROJECT: &str = "
    SELECT idea, version, project, title, in_the_trash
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

impl PostgresIdeaCatalog {
    async fn after(
        &self,
        project: &ProjectLink,
        after: Option<IdeaId>,
        at_most: usize,
        trash: InTheTrash,
    ) -> Result<Vec<IdeaSummary>, CatalogError> {
        let found = sqlx::query(IN_PROJECT_AFTER)
            .bind(project.to_string())
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .bind(trash.is_included())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }
}

fn to_summary(row: &PgRow) -> Result<IdeaSummary, CatalogError> {
    let idea: String = row.try_get("idea").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let title: String = row.try_get("title").map_err(CatalogError::backend)?;
    let in_the_trash: bool = row.try_get("in_the_trash").map_err(CatalogError::backend)?;

    Ok(IdeaSummary {
        id: idea.parse().map_err(CatalogError::backend)?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        project: ProjectLink::from(project.as_str()),
        title: IdeaTitle::new(&title).map_err(CatalogError::backend)?,
        in_the_trash,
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
            .bind(summary.in_the_trash)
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
        trash: InTheTrash,
    ) -> Result<Vec<IdeaSummary>, CatalogError> {
        self.after(project, after, at_most, trash).await
    }

    async fn ids_after(
        &self,
        after: Option<IdeaId>,
        at_most: usize,
    ) -> Result<Vec<IdeaId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|idea| idea.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<IdeaSummary>, CatalogError> {
        let found = sqlx::query(IN_PROJECT)
            .bind(project.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn count_in_project(
        &self,
        project: &ProjectLink,
        trash: InTheTrash,
    ) -> Result<usize, CatalogError> {
        let held: i64 = sqlx::query_scalar(COUNT_IN_PROJECT)
            .bind(project.to_string())
            .bind(trash.is_included())
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        usize::try_from(held).map_err(CatalogError::backend)
    }
}
