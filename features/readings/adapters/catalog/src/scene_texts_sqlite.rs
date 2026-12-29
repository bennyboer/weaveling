use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use readings_core::{Block, CatalogError, KnownSceneTexts, SceneLink};
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::kept;

const KEEP: &str = "
    INSERT INTO scene_texts (scene, version, blocks)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = ?1)
    ON CONFLICT (scene) DO UPDATE
    SET version = excluded.version, blocks = excluded.blocks
    WHERE scene_texts.version < excluded.version
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('scene', ?1, ?2)
    ON CONFLICT DO NOTHING
";

const FORGET: &str = "DELETE FROM scene_texts WHERE scene = ?1";

const FORGET_TRASHING: &str = "DELETE FROM scenes_in_the_trash WHERE scene = ?1";

const NOTE_TRASHING: &str = "
    INSERT INTO scenes_in_the_trash (scene, in_the_trash, version)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'scene' AND id = ?1)
    ON CONFLICT (scene) DO UPDATE
    SET in_the_trash = excluded.in_the_trash, version = excluded.version
    WHERE scenes_in_the_trash.version < excluded.version
";

const IN_THE_TRASH_AMONG: &str = "SELECT scene FROM scenes_in_the_trash WHERE in_the_trash AND scene IN (SELECT value FROM json_each(?1))";

const TEXTS_OF: &str =
    "SELECT scene, blocks FROM scene_texts WHERE scene IN (SELECT value FROM json_each(?1))";

pub struct SqliteKnownSceneTexts {
    pool: SqlitePool,
}

impl SqliteKnownSceneTexts {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl KnownSceneTexts for SqliteKnownSceneTexts {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        blocks: &[Block],
        version: u64,
    ) -> Result<bool, CatalogError> {
        let kept = sqlx::query(KEEP)
            .bind(scene.as_str())
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .bind(kept::scene_texts::to_column(blocks))
            .execute(transactions::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.rows_affected() > 0)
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
            .execute(transactions::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_TRASHING)
            .bind(scene.as_str())
            .execute(transactions::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(scene.as_str())
            .execute(transactions::sqlite::connection(transaction).map_err(CatalogError::backend)?)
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
    ) -> Result<bool, CatalogError> {
        let noted = sqlx::query(NOTE_TRASHING)
            .bind(scene.as_str())
            .bind(in_the_trash)
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(transactions::sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(noted.rows_affected() > 0)
    }

    async fn in_the_trash_among(
        &self,
        scenes: &[SceneLink],
    ) -> Result<HashSet<SceneLink>, CatalogError> {
        let asked: Vec<&str> = scenes.iter().map(SceneLink::as_str).collect();
        let found: Vec<String> = sqlx::query_scalar(IN_THE_TRASH_AMONG)
            .bind(serde_json::to_string(&asked).expect("names are plain data"))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(found.into_iter().map(SceneLink::from).collect())
    }

    async fn texts_of(
        &self,
        scenes: &[SceneLink],
    ) -> Result<HashMap<SceneLink, Vec<Block>>, CatalogError> {
        let asked: Vec<&str> = scenes.iter().map(SceneLink::as_str).collect();
        let asked = serde_json::to_string(&asked).expect("names are plain data");

        sqlx::query(TEXTS_OF)
            .bind(asked)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let scene: String = row.try_get("scene").map_err(CatalogError::backend)?;
                let blocks: String = row.try_get("blocks").map_err(CatalogError::backend)?;

                Ok((SceneLink::from(scene), kept::scene_texts::read(&blocks)?))
            })
            .collect()
    }
}
