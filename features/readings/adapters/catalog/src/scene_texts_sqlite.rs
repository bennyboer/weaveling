use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use readings_core::{Block, CatalogError, KnownSceneTexts, SceneLink};
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;
use trash_support::{KnownTrash, SqliteKnownTrash};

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

const SCENE: &str = "scene";

const TEXTS_OF: &str =
    "SELECT scene, blocks FROM scene_texts WHERE scene IN (SELECT value FROM json_each(?1))";

pub struct SqliteKnownSceneTexts {
    pool: SqlitePool,
    trash: SqliteKnownTrash,
}

impl SqliteKnownSceneTexts {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            trash: SqliteKnownTrash::new(pool.clone()),
            pool,
        }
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
        self.trash
            .forget(transaction, SCENE, scene.as_str())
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
        self.trash
            .note(transaction, SCENE, scene.as_str(), in_the_trash, version)
            .await
            .map_err(CatalogError::backend)
    }

    async fn in_the_trash_among(
        &self,
        scenes: &[SceneLink],
    ) -> Result<HashSet<SceneLink>, CatalogError> {
        let asked: Vec<&str> = scenes.iter().map(SceneLink::as_str).collect();
        let found = self
            .trash
            .in_the_trash_among(None, SCENE, &asked)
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
