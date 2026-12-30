use async_trait::async_trait;
use scenes_core::{
    CatalogError, Page, ProjectLink, QuotationRestylingProgress, QuotationRestylingStanding,
    QuotationRestylingTaskError, QuotationRestylingTasks, SceneCatalog, SceneEntry, SceneId,
    SceneSummary, SceneTitle,
};
use sqlx::migrate::Migrator;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;
use transactions::postgres;

const LEDGER: &str = "_sqlx_migrations_scene_catalog";

const REMEMBER: &str = "
    INSERT INTO scene_catalog (scene, project)
    SELECT $1, $2
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = $1)
    ON CONFLICT (scene) DO NOTHING
";

const RETITLE: &str = "
    INSERT INTO scene_catalog (scene, project, title, title_version)
    SELECT $1, $2, $3, $4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = $1)
    ON CONFLICT (scene) DO UPDATE
    SET title = excluded.title, title_version = excluded.title_version
    WHERE scene_catalog.title_version < excluded.title_version
";

const NOTE_OPENING: &str = "
    INSERT INTO scene_catalog (scene, project, opening, opening_version)
    SELECT $1, $2, $3, $4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = $1)
    ON CONFLICT (scene) DO UPDATE
    SET opening = excluded.opening, opening_version = excluded.opening_version
    WHERE scene_catalog.opening_version <= excluded.opening_version
";

const NOTE_TRASHING: &str = "
    INSERT INTO scene_catalog (scene, project, in_the_trash, trash_version)
    SELECT $1, $2, $3, $4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = $1)
    ON CONFLICT (scene) DO UPDATE
    SET in_the_trash = excluded.in_the_trash, trash_version = excluded.trash_version
    WHERE scene_catalog.trash_version < excluded.trash_version
";

const SUMMARY_OF: &str = "
    SELECT scene, project, title, opening FROM scene_catalog
    WHERE scene = $1 AND in_the_trash = FALSE
";

const FORGET: &str = "DELETE FROM scene_catalog WHERE scene = $1";

const REWRITE: &str = "
    INSERT INTO scene_catalog
        (scene, project, title, title_version, opening, opening_version, in_the_trash, trash_version)
    SELECT $1, $2, $3, $4, $5, $6, $7, $4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = $1)
    ON CONFLICT (scene) DO UPDATE
    SET project = excluded.project,
        title = CASE WHEN scene_catalog.title_version <= excluded.title_version
            THEN excluded.title ELSE scene_catalog.title END,
        title_version = GREATEST(scene_catalog.title_version, excluded.title_version),
        opening = CASE WHEN scene_catalog.opening_version <= excluded.opening_version
            THEN excluded.opening ELSE scene_catalog.opening END,
        opening_version = GREATEST(scene_catalog.opening_version, excluded.opening_version),
        in_the_trash = CASE WHEN scene_catalog.trash_version <= excluded.trash_version
            THEN excluded.in_the_trash ELSE scene_catalog.in_the_trash END,
        trash_version = GREATEST(scene_catalog.trash_version, excluded.trash_version)
";

const FORGET_GONE: &str = "DELETE FROM scene_catalog WHERE scene = $1 RETURNING project";

const IDS_AFTER: &str = "SELECT scene FROM scene_catalog WHERE scene > $1 ORDER BY scene LIMIT $2";

const COUNT: &str = "SELECT count(*) FROM scene_catalog";

const IN_PROJECT_AFTER: &str = "
    SELECT scene, project, title, opening
    FROM scene_catalog
    WHERE project = $1 AND scene > $2 AND in_the_trash = FALSE
    ORDER BY scene
    LIMIT $3
";

const BEGIN: &str = "
    INSERT INTO quotation_restyling_tasks (project, latest_change, total, cursor)
    VALUES ($1, $2, $3, $4)
    ON CONFLICT (project) DO UPDATE
    SET latest_change = excluded.latest_change, total = excluded.total, done = 0, finished = FALSE, cursor = excluded.cursor
    WHERE quotation_restyling_tasks.latest_change < excluded.latest_change
";

const STANDING: &str = "
    SELECT latest_change, cursor, finished
    FROM quotation_restyling_tasks
    WHERE project = $1
";

const PROGRESSED: &str = "
    UPDATE quotation_restyling_tasks
    SET done = done + $5, finished = $6, cursor = $4
    WHERE project = $1 AND latest_change = $2 AND cursor IS NOT DISTINCT FROM $3 AND finished = FALSE
";

const FORGET_TASK: &str = "DELETE FROM quotation_restyling_tasks WHERE project = $1";

const PROGRESS: &str = "
    SELECT latest_change, total, done, finished
    FROM quotation_restyling_tasks
    WHERE project = $1
";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

pub struct PostgresSceneCatalog {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresSceneCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
    }
}

fn to_summary(row: &sqlx::postgres::PgRow) -> Result<SceneSummary, CatalogError> {
    let scene: String = row.try_get("scene").map_err(CatalogError::backend)?;
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let title: String = row.try_get("title").map_err(CatalogError::backend)?;
    let opening: String = row.try_get("opening").map_err(CatalogError::backend)?;

    Ok(SceneSummary {
        id: scene.parse().map_err(CatalogError::backend)?,
        project: ProjectLink::from(project),
        title: SceneTitle::new(&title).map_err(CatalogError::backend)?,
        opening,
    })
}

#[async_trait]
impl SceneCatalog for PostgresSceneCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER)
            .bind(id.to_string())
            .bind(project.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn retitle(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        title: &SceneTitle,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(RETITLE)
            .bind(id.to_string())
            .bind(project.to_string())
            .bind(title.as_str())
            .bind(i64::try_from(version).expect("a version fits a signed 64-bit column"))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn note_opening(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        opening: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(NOTE_OPENING)
            .bind(id.to_string())
            .bind(project.to_string())
            .bind(opening)
            .bind(i64::try_from(version).expect("a version fits a signed 64-bit column"))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        project: &ProjectLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(NOTE_TRASHING)
            .bind(id.to_string())
            .bind(project.to_string())
            .bind(in_the_trash)
            .bind(i64::try_from(version).expect("a version fits a signed 64-bit column"))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        _project: &ProjectLink,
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

    async fn rewrite(
        &self,
        transaction: &mut Transaction,
        entry: &SceneEntry,
    ) -> Result<(), CatalogError> {
        sqlx::query(REWRITE)
            .bind(entry.id.to_string())
            .bind(entry.project.to_string())
            .bind(entry.title.as_str())
            .bind(i64::try_from(entry.version).expect("a version fits a signed 64-bit column"))
            .bind(&entry.opening)
            .bind(
                i64::try_from(entry.prose_version).expect("a version fits a signed 64-bit column"),
            )
            .bind(entry.in_the_trash)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_gone(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        at: OffsetDateTime,
    ) -> Result<Option<ProjectLink>, CatalogError> {
        self.tombstones
            .lay(transaction, crate::TOMBSTONE_KIND, &id.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;
        let project: Option<String> = sqlx::query_scalar(FORGET_GONE)
            .bind(id.to_string())
            .fetch_optional(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(project.map(ProjectLink::from))
    }

    async fn ids_after(
        &self,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|scene| scene.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }

    async fn summary_of(&self, id: SceneId) -> Result<Option<SceneSummary>, CatalogError> {
        sqlx::query(SUMMARY_OF)
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .as_ref()
            .map(to_summary)
            .transpose()
    }

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneSummary>, CatalogError> {
        sqlx::query(IN_PROJECT_AFTER)
            .bind(project.to_string())
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(i64::try_from(at_most).expect("a page size fits a signed 64-bit column"))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_summary)
            .collect()
    }
}

pub struct PostgresQuotationRestylingTasks {
    pool: PgPool,
}

impl PostgresQuotationRestylingTasks {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn in_column(count: u64) -> i64 {
    i64::try_from(count).expect("a count fits a signed 64-bit column")
}

fn counted(row: &sqlx::postgres::PgRow, column: &str) -> Result<u64, QuotationRestylingTaskError> {
    let stored: i64 = row
        .try_get(column)
        .map_err(QuotationRestylingTaskError::backend)?;

    u64::try_from(stored).map_err(QuotationRestylingTaskError::backend)
}

#[async_trait]
impl QuotationRestylingTasks for PostgresQuotationRestylingTasks {
    async fn begin(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        change: u64,
        total: u64,
        cursor: Option<&str>,
    ) -> Result<bool, QuotationRestylingTaskError> {
        let written = sqlx::query(BEGIN)
            .bind(project.to_string())
            .bind(in_column(change))
            .bind(in_column(total))
            .bind(cursor)
            .execute(
                postgres::connection(transaction).map_err(QuotationRestylingTaskError::backend)?,
            )
            .await
            .map_err(QuotationRestylingTaskError::backend)?;

        Ok(written.rows_affected() == 1)
    }

    async fn standing(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<Option<QuotationRestylingStanding>, QuotationRestylingTaskError> {
        let Some(row) = sqlx::query(STANDING)
            .bind(project.to_string())
            .fetch_optional(
                postgres::connection(transaction).map_err(QuotationRestylingTaskError::backend)?,
            )
            .await
            .map_err(QuotationRestylingTaskError::backend)?
        else {
            return Ok(None);
        };

        Ok(Some(QuotationRestylingStanding {
            change: counted(&row, "latest_change")?,
            cursor: row
                .try_get("cursor")
                .map_err(QuotationRestylingTaskError::backend)?,
            finished: row
                .try_get("finished")
                .map_err(QuotationRestylingTaskError::backend)?,
        }))
    }

    async fn progressed(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        change: u64,
        page: Page<'_>,
        finished: bool,
    ) -> Result<bool, QuotationRestylingTaskError> {
        let written = sqlx::query(PROGRESSED)
            .bind(project.to_string())
            .bind(in_column(change))
            .bind(page.from)
            .bind(page.to)
            .bind(in_column(page.done))
            .bind(finished)
            .execute(
                postgres::connection(transaction).map_err(QuotationRestylingTaskError::backend)?,
            )
            .await
            .map_err(QuotationRestylingTaskError::backend)?;

        Ok(written.rows_affected() == 1)
    }

    async fn progress(
        &self,
        project: &ProjectLink,
    ) -> Result<Option<QuotationRestylingProgress>, QuotationRestylingTaskError> {
        let Some(row) = sqlx::query(PROGRESS)
            .bind(project.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(QuotationRestylingTaskError::backend)?
        else {
            return Ok(None);
        };

        Ok(Some(QuotationRestylingProgress {
            change: counted(&row, "latest_change")?,
            total: counted(&row, "total")?,
            done: counted(&row, "done")?,
            finished: row
                .try_get("finished")
                .map_err(QuotationRestylingTaskError::backend)?,
        }))
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), QuotationRestylingTaskError> {
        sqlx::query(FORGET_TASK)
            .bind(project.to_string())
            .execute(
                postgres::connection(transaction).map_err(QuotationRestylingTaskError::backend)?,
            )
            .await
            .map_err(QuotationRestylingTaskError::backend)?;

        Ok(())
    }
}
