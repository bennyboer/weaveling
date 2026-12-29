use appearances_core::{
    AppearanceCatalog, AssetLink, CatalogError, IdeaLink, Place, ProjectLink, SceneLink,
    SectionLink, Subject,
};
use async_trait::async_trait;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;
use transactions::postgres;

const IDEA: &str = "idea";
const ASSET: &str = "asset";

const SCENE: &str = "scene";
const SECTION: &str = "section";

const MARK: &str = "
    INSERT INTO appearances (subject_type, subject_id, place_type, place_id, version, present)
    SELECT $1, $2, $3, $4, $5, $6
    WHERE NOT EXISTS (
            SELECT 1 FROM tombstones WHERE kind = $1 AND id = $2
        )
        AND NOT EXISTS (
            SELECT 1 FROM tombstones WHERE kind = $3 AND id = $4
        )
    ON CONFLICT (subject_type, subject_id, place_type, place_id) DO UPDATE
    SET version = excluded.version, present = excluded.present
    WHERE appearances.version <= excluded.version
";

const FORGET_SUBJECT: &str = "DELETE FROM appearances WHERE subject_type = $1 AND subject_id = $2";

const FORGET_PLACE: &str = "
    DELETE FROM appearances WHERE place_type = $1 AND place_id = $2
    RETURNING subject_type, subject_id, present
";

const REMEMBER_PROJECT: &str = "
    INSERT INTO subject_projects (subject_type, subject_id, project, gone)
    VALUES ($1, $2, $3, EXISTS (SELECT 1 FROM tombstones WHERE kind = $1 AND id = $2))
    ON CONFLICT (subject_type, subject_id) DO UPDATE SET project = excluded.project
";

const MARK_PROJECT_GONE: &str =
    "UPDATE subject_projects SET gone = TRUE WHERE subject_type = $1 AND subject_id = $2";

const FORGET_PROJECTS_OF_SUBJECTS_LONG_GONE: &str = "
    DELETE FROM subject_projects
    WHERE gone AND NOT EXISTS (
        SELECT 1 FROM tombstones
        WHERE kind = subject_projects.subject_type AND id = subject_projects.subject_id
    )
";

const PROJECT_OF: &str =
    "SELECT project FROM subject_projects WHERE subject_type = $1 AND subject_id = $2";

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
    WHERE appearances.subject_type = $1 AND appearances.subject_id = $2 AND appearances.present
        AND NOT EXISTS (
            SELECT 1 FROM places_in_the_trash
            WHERE places_in_the_trash.place_type = appearances.place_type
                AND places_in_the_trash.place_id = appearances.place_id
                AND places_in_the_trash.in_the_trash
        )
    ORDER BY appearances.place_type, appearances.place_id
";

const REMEMBER_PLACE_PROJECT: &str = "
    INSERT INTO place_projects (place_type, place_id, project)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (
        SELECT 1 FROM tombstones WHERE kind = $1 AND id = $2
    )
    ON CONFLICT (place_type, place_id) DO UPDATE SET project = excluded.project
";

const LAY_TOMBSTONES_OF_PROJECT: &str = "
    INSERT INTO tombstones (kind, id, laid_at)
    SELECT place_type, place_id, $2 FROM place_projects WHERE project = $1
    ON CONFLICT DO NOTHING
";

const FORGET_APPEARANCES_OF_PROJECT: &str = "
    DELETE FROM appearances WHERE (place_type, place_id) IN (
        SELECT place_type, place_id FROM place_projects WHERE project = $1
    )
    RETURNING subject_type, subject_id, present
";

const FORGET_PLACE_PROJECTS_OF_PROJECT: &str = "DELETE FROM place_projects WHERE project = $1";

const NOTE_TRASHING: &str = "
    INSERT INTO places_in_the_trash (place_type, place_id, in_the_trash, version)
    SELECT $1, $2, $3, $4
    WHERE NOT EXISTS (
        SELECT 1 FROM tombstones WHERE kind = $1 AND id = $2
    )
    ON CONFLICT (place_type, place_id) DO UPDATE
    SET in_the_trash = excluded.in_the_trash, version = excluded.version
    WHERE places_in_the_trash.version < excluded.version
";

const APPEARING_IN: &str = "
    SELECT subject_type, subject_id, present FROM appearances
    WHERE place_type = $1 AND place_id = $2 AND present
";

const FORGET_TRASHING: &str =
    "DELETE FROM places_in_the_trash WHERE place_type = $1 AND place_id = $2";

const FORGET_TRASHING_OF_PROJECT: &str = "
    DELETE FROM places_in_the_trash WHERE (place_type, place_id) IN (
        SELECT place_type, place_id FROM place_projects WHERE project = $1
    )
";

const FORGET_PLACE_PROJECT: &str =
    "DELETE FROM place_projects WHERE place_type = $1 AND place_id = $2";

const TELL_ASSETS: &str = "
    INSERT INTO assets_told (place_type, place_id, version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (
        SELECT 1 FROM tombstones WHERE kind = $1 AND id = $2
    )
    ON CONFLICT (place_type, place_id) DO UPDATE
    SET version = excluded.version
    WHERE assets_told.version <= excluded.version
";

const ASSETS_HELD: &str = "
    SELECT subject_id FROM appearances
    WHERE subject_type = $1 AND place_type = $2 AND place_id = $3 AND present
";

const FORGET_ASSETS_TOLD: &str = "DELETE FROM assets_told WHERE place_type = $1 AND place_id = $2";

const FORGET_ASSETS_TOLD_OF_PROJECT: &str = "
    DELETE FROM assets_told WHERE (place_type, place_id) IN (
        SELECT place_type, place_id FROM place_projects WHERE project = $1
    )
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

pub struct PostgresAppearanceCatalog {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresAppearanceCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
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
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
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

fn to_subject(row: &PgRow) -> Result<Option<Subject>, CatalogError> {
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

fn place_from(row: &PgRow) -> Result<Place, CatalogError> {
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
impl AppearanceCatalog for PostgresAppearanceCatalog {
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
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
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
            .fetch_all(postgres::connection(transaction).map_err(CatalogError::backend)?)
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

        self.tombstones
            .lay(transaction, subject_type, subject_id, at)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_SUBJECT)
            .bind(subject_type)
            .bind(subject_id)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(MARK_PROJECT_GONE)
            .bind(subject_type)
            .bind(subject_id)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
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

        self.tombstones
            .lay(transaction, place_type, place_id, at)
            .await
            .map_err(CatalogError::backend)?;
        let forgotten = sqlx::query(FORGET_PLACE)
            .bind(place_type)
            .bind(place_id)
            .fetch_all(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_ASSETS_TOLD)
            .bind(place_type)
            .bind(place_id)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_PLACE_PROJECT)
            .bind(place_type)
            .bind(place_id)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_TRASHING)
            .bind(place_type)
            .bind(place_id)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        let mut appeared = Vec::new();
        for row in &forgotten {
            appeared.extend(to_subject(row)?);
        }
        appeared.sort();

        Ok(appeared)
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        in_the_trash: bool,
        version: u64,
    ) -> Result<Vec<Subject>, CatalogError> {
        let (place_type, place_id) = place_type_and_id(place);

        sqlx::query(NOTE_TRASHING)
            .bind(place_type)
            .bind(place_id)
            .bind(in_the_trash)
            .bind(i64::try_from(version).expect("a version fits a signed 64-bit column"))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        let appearing = sqlx::query(APPEARING_IN)
            .bind(place_type)
            .bind(place_id)
            .fetch_all(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        let mut subjects = Vec::new();
        for row in &appearing {
            subjects.extend(to_subject(row)?);
        }
        subjects.sort();

        Ok(subjects)
    }

    async fn forget_projects_of_subjects_long_gone(
        &self,
        transaction: &mut Transaction,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_PROJECTS_OF_SUBJECTS_LONG_GONE)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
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
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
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
        sqlx::query(LAY_TOMBSTONES_OF_PROJECT)
            .bind(project.as_str())
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        let forgotten = sqlx::query(FORGET_APPEARANCES_OF_PROJECT)
            .bind(project.as_str())
            .fetch_all(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_ASSETS_TOLD_OF_PROJECT)
            .bind(project.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_TRASHING_OF_PROJECT)
            .bind(project.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_PLACE_PROJECTS_OF_PROJECT)
            .bind(project.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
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
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}
