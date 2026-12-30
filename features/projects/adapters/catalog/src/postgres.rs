use async_trait::async_trait;
use eventsourcing::Version;
use projects_core::{CatalogError, ProjectCatalog, ProjectId, ProjectName, ProjectSummary};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;

use crate::TOMBSTONE_KIND;
use transactions::postgres;

const REMEMBER: &str = "
    INSERT INTO project_summaries (project, version, name, created_at, updated_at, trashed_until)
    SELECT $1, $2, $3, $4, $5, $6
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'project' AND id = $1)
    ON CONFLICT (project) DO UPDATE
    SET version    = EXCLUDED.version,
        name       = EXCLUDED.name,
        created_at = EXCLUDED.created_at,
        updated_at = EXCLUDED.updated_at,
        trashed_until = EXCLUDED.trashed_until
    WHERE project_summaries.version <= EXCLUDED.version
";

const FORGET: &str = "DELETE FROM project_summaries WHERE project = $1";

const ALL: &str = "
    SELECT project, version, name, created_at, updated_at, trashed_until
    FROM project_summaries
    WHERE trashed_until IS NULL
    ORDER BY project DESC
";

const IN_THE_TRASH: &str = "
    SELECT project, version, name, created_at, updated_at, trashed_until
    FROM project_summaries
    WHERE trashed_until IS NOT NULL
    ORDER BY trashed_until, project
";

const AMONG: &str = "
    SELECT project, version, name, created_at, updated_at, trashed_until
    FROM project_summaries
    WHERE project = ANY($1) AND trashed_until IS NULL
    ORDER BY project DESC
";

const IDS_AFTER: &str =
    "SELECT project FROM project_summaries WHERE project > $1 ORDER BY project LIMIT $2";

const COUNT: &str = "SELECT COUNT(*) FROM project_summaries";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

pub struct PostgresProjectCatalog {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresProjectCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
    }
}

fn unreadable(column: &str, stored: i64) -> CatalogError {
    CatalogError::Backend(format!("{column} holds {stored}, which is no time").into())
}

fn moment_in(row: &PgRow, column: &str) -> Result<OffsetDateTime, CatalogError> {
    let stored: i64 = row.try_get(column).map_err(CatalogError::backend)?;

    clock::from_microseconds(stored).ok_or_else(|| unreadable(column, stored))
}

fn maybe_moment_in(row: &PgRow, column: &str) -> Result<Option<OffsetDateTime>, CatalogError> {
    let stored: Option<i64> = row.try_get(column).map_err(CatalogError::backend)?;

    stored
        .map(|stored| clock::from_microseconds(stored).ok_or_else(|| unreadable(column, stored)))
        .transpose()
}

fn to_summary(row: &PgRow) -> Result<ProjectSummary, CatalogError> {
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let name: String = row.try_get("name").map_err(CatalogError::backend)?;

    Ok(ProjectSummary {
        id: project.parse().map_err(CatalogError::backend)?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        name: ProjectName::new(&name).map_err(CatalogError::backend)?,
        created_at: moment_in(row, "created_at")?,
        updated_at: moment_in(row, "updated_at")?,
        trashed_until: maybe_moment_in(row, "trashed_until")?,
    })
}

#[async_trait]
impl ProjectCatalog for PostgresProjectCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &ProjectSummary,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(summary.version.count() as i64)
            .bind(summary.name.as_str())
            .bind(clock::in_microseconds(summary.created_at))
            .bind(clock::in_microseconds(summary.updated_at))
            .bind(summary.trashed_until.map(clock::in_microseconds))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &ProjectId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, TOMBSTONE_KIND, &id.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(id.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn all(&self) -> Result<Vec<ProjectSummary>, CatalogError> {
        let found = sqlx::query(ALL)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn in_the_trash(&self) -> Result<Vec<ProjectSummary>, CatalogError> {
        let found = sqlx::query(IN_THE_TRASH)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn ids_after(
        &self,
        after: Option<ProjectId>,
        at_most: usize,
    ) -> Result<Vec<ProjectId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|project| project.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }

    async fn among(&self, ids: &[ProjectId]) -> Result<Vec<ProjectSummary>, CatalogError> {
        let found = sqlx::query(AMONG)
            .bind(ids.iter().map(ToString::to_string).collect::<Vec<String>>())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }
}
