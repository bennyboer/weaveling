use appearances_core::{
    AppearanceCatalog, AssetLink, CatalogError, IdeaLink, Place, ProjectLink, SceneLink,
    SectionLink, Subject,
};
use async_trait::async_trait;
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

const IDEA: &str = "idea";
const ASSET: &str = "asset";

const SCENE: &str = "scene";
const SECTION: &str = "section";

const MARK: &str = "
    INSERT INTO appearances (subject_type, subject_id, place_type, place_id, version, present)
    SELECT ?1, ?2, ?3, ?4, ?5, ?6
    WHERE NOT EXISTS (
            SELECT 1 FROM subject_tombstones WHERE subject_type = ?1 AND subject_id = ?2
        )
        AND NOT EXISTS (
            SELECT 1 FROM place_tombstones WHERE place_type = ?3 AND place_id = ?4
        )
    ON CONFLICT (subject_type, subject_id, place_type, place_id) DO UPDATE
    SET version = excluded.version, present = excluded.present
    WHERE appearances.version <= excluded.version
";

const LAY_SUBJECT_TOMBSTONE: &str = "
    INSERT INTO subject_tombstones (subject_type, subject_id, laid_at)
    VALUES (?1, ?2, ?3)
    ON CONFLICT DO NOTHING
";

const FORGET_SUBJECT: &str = "DELETE FROM appearances WHERE subject_type = ?1 AND subject_id = ?2";

const LAY_PLACE_TOMBSTONE: &str = "
    INSERT INTO place_tombstones (place_type, place_id, laid_at)
    VALUES (?1, ?2, ?3)
    ON CONFLICT DO NOTHING
";

const FORGET_PLACE: &str = "
    DELETE FROM appearances WHERE place_type = ?1 AND place_id = ?2
    RETURNING subject_type, subject_id, present
";

const REMEMBER_PROJECT: &str = "
    INSERT INTO subject_projects (subject_type, subject_id, project)
    VALUES (?1, ?2, ?3)
    ON CONFLICT (subject_type, subject_id) DO UPDATE SET project = excluded.project
";

const FORGET_PROJECTS_OF_OLD_TOMBSTONES: &str = "
    DELETE FROM subject_projects WHERE (subject_type, subject_id) IN (
        SELECT subject_type, subject_id FROM subject_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, subject_type, subject_id
        LIMIT ?2
    )
";

const FORGET_OLD_SUBJECT_TOMBSTONES: &str = "
    DELETE FROM subject_tombstones WHERE (subject_type, subject_id) IN (
        SELECT subject_type, subject_id FROM subject_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, subject_type, subject_id
        LIMIT ?2
    )
";

const FORGET_OLD_PLACE_TOMBSTONES: &str = "
    DELETE FROM place_tombstones WHERE (place_type, place_id) IN (
        SELECT place_type, place_id FROM place_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at
        LIMIT ?2
    )
";

const PROJECT_OF: &str =
    "SELECT project FROM subject_projects WHERE subject_type = ?1 AND subject_id = ?2";

const PLACES_OF: &str = "
    SELECT appearances.place_type, appearances.place_id
    FROM appearances
    JOIN subject_projects
        ON subject_projects.subject_type = appearances.subject_type
        AND subject_projects.subject_id = appearances.subject_id
    JOIN place_projects
        ON place_projects.place_type = appearances.place_type
        AND place_projects.place_id = appearances.place_id
        AND place_projects.project = subject_projects.project
    WHERE appearances.subject_type = ?1 AND appearances.subject_id = ?2 AND appearances.present
    ORDER BY appearances.place_type, appearances.place_id
";

const REMEMBER_PLACE_PROJECT: &str = "
    INSERT INTO place_projects (place_type, place_id, project)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (
        SELECT 1 FROM place_tombstones WHERE place_type = ?1 AND place_id = ?2
    )
    ON CONFLICT (place_type, place_id) DO UPDATE SET project = excluded.project
";

const LAY_TOMBSTONES_OF_PROJECT: &str = "
    INSERT INTO place_tombstones (place_type, place_id, laid_at)
    SELECT place_type, place_id, ?2 FROM place_projects WHERE project = ?1
    ON CONFLICT DO NOTHING
";

const FORGET_APPEARANCES_OF_PROJECT: &str = "
    DELETE FROM appearances WHERE (place_type, place_id) IN (
        SELECT place_type, place_id FROM place_projects WHERE project = ?1
    )
    RETURNING subject_type, subject_id, present
";

const FORGET_PLACE_PROJECTS_OF_PROJECT: &str = "DELETE FROM place_projects WHERE project = ?1";

const LAY_PROJECT_TOMBSTONE: &str = "
    INSERT INTO project_tombstones (project, laid_at)
    VALUES (?1, ?2)
    ON CONFLICT DO NOTHING
";

const FORGET_OLD_PROJECT_TOMBSTONES: &str = "
    DELETE FROM project_tombstones WHERE project IN (
        SELECT project FROM project_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, project
        LIMIT ?2
    )
";

const PROJECT_FORGOTTEN: &str = "SELECT 1 FROM project_tombstones WHERE project = ?1";

const FORGET_PLACE_PROJECT: &str =
    "DELETE FROM place_projects WHERE place_type = ?1 AND place_id = ?2";

const TELL_ASSETS: &str = "
    INSERT INTO assets_told (place_type, place_id, version)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (
        SELECT 1 FROM place_tombstones WHERE place_type = ?1 AND place_id = ?2
    )
    ON CONFLICT (place_type, place_id) DO UPDATE
    SET version = excluded.version
    WHERE assets_told.version <= excluded.version
";

const ASSETS_HELD: &str = "
    SELECT subject_id FROM appearances
    WHERE subject_type = ?1 AND place_type = ?2 AND place_id = ?3 AND present
";

const FORGET_ASSETS_TOLD: &str = "DELETE FROM assets_told WHERE place_type = ?1 AND place_id = ?2";

const FORGET_ASSETS_TOLD_OF_PROJECT: &str = "
    DELETE FROM assets_told WHERE (place_type, place_id) IN (
        SELECT place_type, place_id FROM place_projects WHERE project = ?1
    )
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/sqlite")
}

pub struct SqliteAppearanceCatalog {
    pool: SqlitePool,
}

impl SqliteAppearanceCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
    async fn mark(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
        present: bool,
    ) -> Result<(), CatalogError> {
        let (subject_type, subject_id) = subject_type_and_id(subject);
        let (place_type, place_id) = place_type_and_id(place);

        sqlx::query(MARK)
            .bind(subject_type)
            .bind(subject_id)
            .bind(place_type)
            .bind(place_id)
            .bind(i64::try_from(version).expect("a version fits a signed 64-bit column"))
            .bind(present)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}

fn subject_type_and_id(subject: &Subject) -> (&'static str, &str) {
    match subject {
        Subject::Idea(idea) => (IDEA, idea.as_str()),
        Subject::Asset(asset) => (ASSET, asset.as_str()),
    }
}

fn place_type_and_id(place: &Place) -> (&'static str, &str) {
    match place {
        Place::Scene(scene) => (SCENE, scene.as_str()),
        Place::Section(section) => (SECTION, section.as_str()),
    }
}

fn to_subject(row: &SqliteRow) -> Result<Option<Subject>, CatalogError> {
    let subject_type: String = row.try_get("subject_type").map_err(CatalogError::backend)?;
    let subject_id: String = row.try_get("subject_id").map_err(CatalogError::backend)?;
    let present: bool = row.try_get("present").map_err(CatalogError::backend)?;

    if !present {
        return Ok(None);
    }

    match subject_type.as_str() {
        IDEA => Ok(Some(Subject::Idea(IdeaLink::from(subject_id)))),
        ASSET => Ok(Some(Subject::Asset(AssetLink::from(subject_id)))),
        unknown => Err(CatalogError::Backend(
            format!("an appearance of a type of subject nothing writes: {unknown}").into(),
        )),
    }
}

fn place_from(row: &SqliteRow) -> Result<Place, CatalogError> {
    let place_type: String = row.try_get("place_type").map_err(CatalogError::backend)?;
    let place_id: String = row.try_get("place_id").map_err(CatalogError::backend)?;

    match place_type.as_str() {
        SCENE => Ok(Place::Scene(SceneLink::from(place_id))),
        SECTION => Ok(Place::Section(SectionLink::from(place_id))),
        unknown => Err(CatalogError::Backend(
            format!("an appearance at a type of place nothing writes: {unknown}").into(),
        )),
    }
}

#[async_trait]
impl AppearanceCatalog for SqliteAppearanceCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.mark(transaction, subject, place, version, true).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.mark(transaction, subject, place, version, false).await
    }

    async fn remember_assets(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        assets: &[AssetLink],
        version: u64,
    ) -> Result<(), CatalogError> {
        let (place_type, place_id) = place_type_and_id(place);

        let newest = sqlx::query(TELL_ASSETS)
            .bind(place_type)
            .bind(place_id)
            .bind(i64::try_from(version).expect("a version fits a signed 64-bit column"))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected()
            > 0;
        if !newest {
            return Ok(());
        }
        let held: Vec<String> = sqlx::query_scalar(ASSETS_HELD)
            .bind(ASSET)
            .bind(place_type)
            .bind(place_id)
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        let told: Vec<Subject> = assets.iter().cloned().map(Subject::Asset).collect();

        for gone in held
            .into_iter()
            .map(|held| Subject::Asset(AssetLink::from(held)))
            .filter(|held| !told.contains(held))
        {
            self.mark(transaction, &gone, place, version, false).await?;
        }
        for asset in &told {
            self.mark(transaction, asset, place, version, true).await?;
        }

        Ok(())
    }

    async fn forget_subject(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let (subject_type, subject_id) = subject_type_and_id(subject);

        sqlx::query(LAY_SUBJECT_TOMBSTONE)
            .bind(subject_type)
            .bind(subject_id)
            .bind(clock::text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_SUBJECT)
            .bind(subject_type)
            .bind(subject_id)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_place(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError> {
        let (place_type, place_id) = place_type_and_id(place);

        sqlx::query(LAY_PLACE_TOMBSTONE)
            .bind(place_type)
            .bind(place_id)
            .bind(clock::text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        let forgotten = sqlx::query(FORGET_PLACE)
            .bind(place_type)
            .bind(place_id)
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_ASSETS_TOLD)
            .bind(place_type)
            .bind(place_id)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_PLACE_PROJECT)
            .bind(place_type)
            .bind(place_id)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        let mut appeared = Vec::new();
        for row in &forgotten {
            appeared.extend(to_subject(row)?);
        }
        appeared.sort();

        Ok(appeared)
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        let before = clock::text::to_text(before);
        let at_most = i64::try_from(at_most).unwrap_or(i64::MAX);
        let mut forgotten = 0;

        sqlx::query(FORGET_PROJECTS_OF_OLD_TOMBSTONES)
            .bind(&before)
            .bind(at_most)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        for long_gone in [
            FORGET_OLD_SUBJECT_TOMBSTONES,
            FORGET_OLD_PLACE_TOMBSTONES,
            FORGET_OLD_PROJECT_TOMBSTONES,
        ] {
            forgotten += sqlx::query(long_gone)
                .bind(&before)
                .bind(at_most)
                .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?
                .rows_affected();
        }

        Ok(forgotten)
    }

    async fn places_of(&self, subject: &Subject) -> Result<Vec<Place>, CatalogError> {
        let (subject_type, subject_id) = subject_type_and_id(subject);

        sqlx::query(PLACES_OF)
            .bind(subject_type)
            .bind(subject_id)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(place_from)
            .collect()
    }

    async fn remember_project(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        let (subject_type, subject_id) = subject_type_and_id(subject);

        sqlx::query(REMEMBER_PROJECT)
            .bind(subject_type)
            .bind(subject_id)
            .bind(project.as_str())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn project_of(&self, subject: &Subject) -> Result<Option<ProjectLink>, CatalogError> {
        let (subject_type, subject_id) = subject_type_and_id(subject);

        let kept: Option<String> = sqlx::query_scalar(PROJECT_OF)
            .bind(subject_type)
            .bind(subject_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.map(ProjectLink::from))
    }

    async fn forget_places_of_project(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError> {
        sqlx::query(LAY_PROJECT_TOMBSTONE)
            .bind(project.as_str())
            .bind(clock::text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(LAY_TOMBSTONES_OF_PROJECT)
            .bind(project.as_str())
            .bind(clock::text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        let forgotten = sqlx::query(FORGET_APPEARANCES_OF_PROJECT)
            .bind(project.as_str())
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_ASSETS_TOLD_OF_PROJECT)
            .bind(project.as_str())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_PLACE_PROJECTS_OF_PROJECT)
            .bind(project.as_str())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        let mut appeared = Vec::new();
        for row in &forgotten {
            appeared.extend(to_subject(row)?);
        }
        appeared.sort();
        appeared.dedup();

        Ok(appeared)
    }

    async fn is_project_forgotten(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError> {
        Ok(sqlx::query(PROJECT_FORGOTTEN)
            .bind(project.as_str())
            .fetch_optional(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .is_some())
    }

    async fn remember_place_project(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        let (place_type, place_id) = place_type_and_id(place);

        sqlx::query(REMEMBER_PLACE_PROJECT)
            .bind(place_type)
            .bind(place_id)
            .bind(project.as_str())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}
