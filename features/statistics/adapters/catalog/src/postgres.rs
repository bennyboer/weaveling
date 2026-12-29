use async_trait::async_trait;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use statistics_core::{CatalogError, ProjectLink, SceneLink, WordCount, WordCountCatalog};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

const KEEP: &str = "
    INSERT INTO word_counts (scene, project, words, version)
    SELECT $1, $2, $3, $4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = $1)
    ON CONFLICT (scene) DO UPDATE
    SET project = excluded.project, words = excluded.words, version = excluded.version
    WHERE word_counts.version <= excluded.version
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('scene', $1, $2)
    ON CONFLICT DO NOTHING
";

const COUNT_OF: &str = "SELECT words FROM word_counts WHERE scene = $1";

const FORGET: &str = "DELETE FROM word_counts WHERE scene = $1";

const FORGET_TRASHING: &str = "DELETE FROM scenes_in_the_trash WHERE scene = $1";

const NOTE_TRASHING: &str = "
    INSERT INTO scenes_in_the_trash (scene, in_the_trash, version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = $1)
    ON CONFLICT (scene) DO UPDATE
    SET in_the_trash = excluded.in_the_trash, version = excluded.version
    WHERE scenes_in_the_trash.version < excluded.version
";

const IN_PROJECT: &str = "
    SELECT scene, words FROM word_counts
    WHERE project = $1
    AND NOT EXISTS (
        SELECT 1 FROM scenes_in_the_trash
        WHERE scenes_in_the_trash.scene = word_counts.scene AND in_the_trash
    )
    ORDER BY scene
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

pub struct PostgresWordCountCatalog {
    pool: PgPool,
}

impl PostgresWordCountCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn count_from(row: &PgRow) -> Result<WordCount, CatalogError> {
    let scene: String = row.try_get("scene").map_err(CatalogError::backend)?;
    let words: i64 = row.try_get("words").map_err(CatalogError::backend)?;

    Ok(WordCount {
        scene: SceneLink::from(scene),
        words: u64::try_from(words).map_err(CatalogError::backend)?,
    })
}

#[async_trait]
impl WordCountCatalog for PostgresWordCountCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        project: &ProjectLink,
        words: u64,
        version: u64,
    ) -> Result<Option<u64>, CatalogError> {
        sqlx::query(KEEP)
            .bind(scene.as_str())
            .bind(project.as_str())
            .bind(i64::try_from(words).expect("a word count fits a signed 64-bit column"))
            .bind(i64::try_from(version).expect("a version fits a signed 64-bit column"))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        let kept: Option<i64> = sqlx::query_scalar(COUNT_OF)
            .bind(scene.as_str())
            .fetch_optional(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        kept.map(|words| u64::try_from(words).map_err(CatalogError::backend))
            .transpose()
    }

    async fn forget_scene(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_TOMBSTONE)
            .bind(scene.as_str())
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(scene.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_TRASHING)
            .bind(scene.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(NOTE_TRASHING)
            .bind(scene.as_str())
            .bind(in_the_trash)
            .bind(i64::try_from(version).expect("a version fits a signed 64-bit column"))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<WordCount>, CatalogError> {
        sqlx::query(IN_PROJECT)
            .bind(project.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(count_from)
            .collect()
    }
}
