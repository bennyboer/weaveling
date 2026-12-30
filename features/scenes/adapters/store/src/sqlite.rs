use std::collections::BTreeSet;
use std::sync::Arc;

use crate::compaction::COMPACT_AFTER;
use crate::enqueuing::KIND;
use crate::enqueuing::{Mapping, SceneMessageMapping};
use async_trait::async_trait;
use clock::Clock;
use eventsourcing::AccountId;
use outbox::Origin;
use outbox::sqlite;
use scenes_core::{
    Block, IdeaLink, ProjectLink, Scene, SceneChange, SceneId, SceneStore, SceneTitle, StoreError,
};
use sqlx::migrate::Migrator;
use sqlx::{Row, SqliteConnection, SqlitePool};
use time::OffsetDateTime;
use transactions::{SqliteTransactions, Transaction, Transactions};

const REMEMBER: &str = "INSERT INTO scenes (scene, project, title) VALUES (?1, ?2, ?3)";

const KNOWN_AS: &str = "SELECT project, title FROM scenes WHERE scene = ?1";

const PROJECT_OF: &str = "SELECT project FROM scenes WHERE scene = ?1";

const RETITLE: &str = "UPDATE scenes SET title = ?2, version = version + 1 WHERE scene = ?1 RETURNING project, version";

const LINK: &str = "
    INSERT INTO scene_ideas (scene, idea)
    VALUES (?1, ?2)
    ON CONFLICT (scene, idea) DO NOTHING
";

const UNLINK: &str = "DELETE FROM scene_ideas WHERE scene = ?1 AND idea = ?2";

const BUMP: &str =
    "UPDATE scenes SET version = version + 1 WHERE scene = ?1 RETURNING version, project";

const UNLINK_EVERYWHERE: &str = "DELETE FROM scene_ideas WHERE idea = ?1";

const PROSE_MOVED: &str =
    "UPDATE scenes SET prose_version = prose_version + 1, untold = 1 WHERE scene = ?1";

const TRASHED_HELD: &str = "SELECT project, title, trashed_until FROM scenes WHERE scene = ?1";

const TRASH: &str = "UPDATE scenes SET trashed_until = ?2, version = version + 1 WHERE scene = ?1 RETURNING version";

const RESTORE: &str = "
    UPDATE scenes SET trashed_until = NULL, version = version + 1
    WHERE scene = ?1 AND trashed_until IS NOT NULL
    RETURNING project, version
";

const TRASHED_UNTIL: &str = "SELECT trashed_until FROM scenes WHERE scene = ?1";

const TOLD: &str = "UPDATE scenes SET untold = 0 WHERE scene = ?1 AND prose_version = ?2";

const VERSION_OF: &str = "SELECT version FROM scenes WHERE scene = ?1";

const PROSE_VERSION_OF: &str = "SELECT prose_version FROM scenes WHERE scene = ?1";

const HELD_VERSION: &str = "SELECT version FROM scenes WHERE scene = ?1";

const UNTOLD: &str = "
    SELECT scene FROM scenes WHERE untold AND trashed_until IS NULL ORDER BY scene LIMIT ?1
";

const LINKED_IDEAS: &str = "SELECT idea FROM scene_ideas WHERE scene = ?1 ORDER BY seq";

const EXISTS: &str = "SELECT project FROM scenes WHERE scene = ?1";

const COUNT_IN_PROJECT: &str = "SELECT count(*) FROM scenes WHERE project = ?1";

const IN_PROJECT: &str = "
    SELECT scene
    FROM scenes
    WHERE project = ?1 AND scene > ?2
    ORDER BY scene
    LIMIT ?3
";

const IDS_AFTER: &str = "SELECT scene FROM scenes WHERE scene > ?1 ORDER BY scene LIMIT ?2";

const WRITE_SNAPSHOT: &str = "
    INSERT INTO scene_updates (scene, is_snapshot, bytes)
    VALUES (?1, TRUE, ?2)
    RETURNING seq
";

const WRITE_UPDATE: &str = "
    INSERT INTO scene_updates (scene, is_snapshot, bytes)
    VALUES (?1, FALSE, ?2)
";

const TAIL: &str = "
    SELECT count(*)
    FROM scene_updates behind
    WHERE behind.scene = ?1 AND behind.seq > COALESCE((
        SELECT max(newest.seq)
        FROM scene_updates newest
        WHERE newest.scene = ?1 AND newest.is_snapshot
    ), 0)
";

const READ_SINCE_SNAPSHOT: &str = "
    SELECT bytes
    FROM scene_updates
    WHERE scene = ?1 AND seq >= COALESCE((
        SELECT max(seq)
        FROM scene_updates
        WHERE scene = ?1 AND is_snapshot
    ), 0)
    ORDER BY seq
";

const FORGET_BEFORE: &str = "DELETE FROM scene_updates WHERE scene = ?1 AND seq < ?2";

const FORGET: &str = "DELETE FROM scenes WHERE scene = ?1 RETURNING project";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/sqlite")
}

#[derive(Clone)]
pub struct SqliteSceneStore {
    pool: SqlitePool,
    compact_after: i64,
    enqueuing: Option<Mapping>,
}

impl SqliteSceneStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self::compacting_after(pool, COMPACT_AFTER)
    }

    pub fn compacting_after(pool: SqlitePool, updates: i64) -> Self {
        Self {
            pool,
            compact_after: updates,
            enqueuing: None,
        }
    }

    pub fn enqueuing(self, clock: Arc<dyn Clock>, message_for: SceneMessageMapping) -> Self {
        Self {
            enqueuing: Some(Mapping::new(clock, message_for)),
            ..self
        }
    }

    async fn announce(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        change: impl FnOnce(ProjectLink) -> SceneChange,
    ) -> Result<(), StoreError> {
        let project: Option<String> = sqlx::query_scalar(PROJECT_OF)
            .bind(id.to_string())
            .fetch_optional(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;
        let Some(project) = project else {
            return Err(StoreError::NotFound(id));
        };

        self.enqueue_change(transaction, change(ProjectLink::from(project)))
            .await?;

        Ok(())
    }

    async fn enqueue_change(
        &self,
        transaction: &mut Transaction,
        change: SceneChange,
    ) -> Result<(), StoreError> {
        let Some(mapping) = &self.enqueuing else {
            return Ok(());
        };
        let scene = change.scene().to_string();
        let origin = Origin::unversioned(&scene, KIND);

        sqlite::enqueue(transaction, origin, &mapping.message(&change))
            .await
            .map_err(StoreError::backend)
    }

    pub async fn compact(&self, id: SceneId) -> Result<bool, StoreError> {
        let mut transaction = self.begin_writing().await?;

        let found: Option<String> = sqlx::query_scalar(EXISTS)
            .bind(id.to_string())
            .fetch_optional(connection(&mut transaction)?)
            .await
            .map_err(StoreError::backend)?;
        let Some(project) = found else {
            return Err(StoreError::NotFound(id));
        };

        let parts = self.parts(&mut transaction, id).await?;
        if parts.len() as i64 <= self.compact_after {
            return Ok(false);
        }

        let scene = grown(id, ProjectLink::from(project), &parts)?;
        let collapsed: i64 = sqlx::query_scalar(WRITE_SNAPSHOT)
            .bind(id.to_string())
            .bind(scene.everything())
            .fetch_one(connection(&mut transaction)?)
            .await
            .map_err(StoreError::backend)?;

        sqlx::query(FORGET_BEFORE)
            .bind(id.to_string())
            .bind(collapsed)
            .execute(connection(&mut transaction)?)
            .await
            .map_err(StoreError::backend)?;

        transaction.finish().await.map_err(StoreError::backend)?;

        Ok(true)
    }

    async fn begin_writing(&self) -> Result<Transaction, StoreError> {
        SqliteTransactions::new(self.pool.clone())
            .begin()
            .await
            .map_err(StoreError::backend)
    }

    async fn parts(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
    ) -> Result<Vec<Vec<u8>>, StoreError> {
        let found = sqlx::query(READ_SINCE_SNAPSHOT)
            .bind(id.to_string())
            .fetch_all(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;

        Ok(found
            .iter()
            .map(|row| row.get::<Vec<u8>, _>("bytes"))
            .collect())
    }
}

fn grown(id: SceneId, project: ProjectLink, parts: &[Vec<u8>]) -> Result<Scene, StoreError> {
    let scene = Scene::empty(id, project);

    for part in parts {
        scene.apply(part).map_err(StoreError::backend)?;
    }

    Ok(scene)
}

async fn bumped(
    transaction: &mut Transaction,
    id: SceneId,
) -> Result<(u64, ProjectLink), StoreError> {
    let (version, project): (i64, String) = sqlx::query_as(BUMP)
        .bind(id.to_string())
        .fetch_one(connection(transaction)?)
        .await
        .map_err(StoreError::backend)?;

    Ok((
        u64::try_from(version).expect("a version counts up from zero"),
        ProjectLink::from(project),
    ))
}

fn connection(transaction: &mut Transaction) -> Result<&mut SqliteConnection, StoreError> {
    transactions::sqlite::connection(transaction).map_err(StoreError::backend)
}

fn is_taken(failure: &sqlx::Error) -> bool {
    matches!(failure, sqlx::Error::Database(reason) if reason.is_unique_violation())
}

fn is_unknown(failure: &sqlx::Error) -> bool {
    matches!(failure, sqlx::Error::Database(reason) if reason.is_foreign_key_violation())
}

#[async_trait]
impl SceneStore for SqliteSceneStore {
    async fn create(&self, transaction: &mut Transaction, scene: &Scene) -> Result<(), StoreError> {
        let id = scene.id();

        sqlx::query(REMEMBER)
            .bind(id.to_string())
            .bind(scene.project().to_string())
            .bind(scene.title().as_str())
            .execute(connection(transaction)?)
            .await
            .map_err(|failure| match is_taken(&failure) {
                true => StoreError::Conflict(id),
                false => StoreError::backend(failure),
            })?;

        sqlx::query(WRITE_SNAPSHOT)
            .bind(id.to_string())
            .bind(scene.everything())
            .fetch_one(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;

        self.enqueue_change(
            transaction,
            SceneChange::Created {
                scene: id,
                project: scene.project().clone(),
            },
        )
        .await?;

        Ok(())
    }

    async fn load(&self, id: SceneId) -> Result<Scene, StoreError> {
        let found = sqlx::query(READ_SINCE_SNAPSHOT)
            .bind(id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(StoreError::backend)?;

        if found.is_empty() {
            return Err(StoreError::NotFound(id));
        }

        let parts: Vec<Vec<u8>> = found
            .iter()
            .map(|row| row.get::<Vec<u8>, _>("bytes"))
            .collect();

        let (project, title): (String, String) = sqlx::query_as(KNOWN_AS)
            .bind(id.to_string())
            .fetch_one(&self.pool)
            .await
            .map_err(StoreError::backend)?;
        let title = SceneTitle::new(&title).map_err(StoreError::backend)?;

        let ideas: Vec<String> = sqlx::query_scalar(LINKED_IDEAS)
            .bind(id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(StoreError::backend)?;

        Ok(grown(id, ProjectLink::from(project), &parts)?
            .titled(title)
            .linked_to(ideas.into_iter().map(IdeaLink::from).collect()))
    }

    async fn apply(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        update: &[u8],
    ) -> Result<(), StoreError> {
        Scene::assert_readable(update).map_err(|_| StoreError::Unusable(id))?;

        sqlx::query(WRITE_UPDATE)
            .bind(id.to_string())
            .bind(update)
            .execute(connection(transaction)?)
            .await
            .map_err(|failure| match is_unknown(&failure) {
                true => StoreError::NotFound(id),
                false => StoreError::backend(failure),
            })?;
        sqlx::query(PROSE_MOVED)
            .bind(id.to_string())
            .execute(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;
        let tail: i64 = sqlx::query_scalar(TAIL)
            .bind(id.to_string())
            .fetch_one(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;

        if tail > self.compact_after {
            let store = self.clone();
            transaction.after_commit(async move {
                if let Err(why) = store.compact(id).await {
                    tracing::warn!(
                        scene = %id,
                        %why,
                        "compacting a scene failed; it is compacted again after its next update"
                    );
                }
            });
        }

        Ok(())
    }

    async fn retitle(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        title: &SceneTitle,
    ) -> Result<(), StoreError> {
        let retitled: Option<(String, i64)> = sqlx::query_as(RETITLE)
            .bind(id.to_string())
            .bind(title.as_str())
            .fetch_optional(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;
        let Some((project, version)) = retitled else {
            return Err(StoreError::NotFound(id));
        };

        self.enqueue_change(
            transaction,
            SceneChange::Retitled {
                scene: id,
                project: ProjectLink::from(project),
                title: title.clone(),
                version: version as u64,
            },
        )
        .await?;

        Ok(())
    }

    async fn announce_word_count(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        words: usize,
        as_of: u64,
    ) -> Result<(), StoreError> {
        self.announce(transaction, id, |project| SceneChange::WordsCounted {
            scene: id,
            project,
            words,
            version: as_of,
        })
        .await?;
        sqlx::query(TOLD)
            .bind(id.to_string())
            .bind(i64::try_from(as_of).expect("a version fits a signed 64-bit column"))
            .execute(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;

        Ok(())
    }

    async fn announce_opening(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        opening: &str,
        as_of: u64,
    ) -> Result<(), StoreError> {
        self.announce(transaction, id, |project| SceneChange::OpeningChanged {
            scene: id,
            project,
            opening: opening.to_owned(),
            version: as_of,
        })
        .await
    }

    async fn announce_assets(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        assets: &BTreeSet<String>,
        as_of: u64,
    ) -> Result<(), StoreError> {
        self.announce(transaction, id, |project| SceneChange::AssetsChanged {
            scene: id,
            project,
            assets: assets.clone(),
            version: as_of,
        })
        .await
    }

    async fn announce_text(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        blocks: &[Block],
        as_of: u64,
    ) -> Result<(), StoreError> {
        self.announce(transaction, id, |project| SceneChange::TextSettled {
            scene: id,
            project,
            blocks: blocks.to_vec(),
            version: as_of,
        })
        .await
    }

    async fn link(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        idea: &IdeaLink,
    ) -> Result<(), StoreError> {
        let linked = sqlx::query(LINK)
            .bind(id.to_string())
            .bind(idea.as_str())
            .execute(connection(transaction)?)
            .await
            .map_err(|failure| match is_unknown(&failure) {
                true => StoreError::NotFound(id),
                false => StoreError::backend(failure),
            })?;

        if linked.rows_affected() > 0 {
            let (version, project) = bumped(transaction, id).await?;
            self.enqueue_change(
                transaction,
                SceneChange::IdeaLinked {
                    scene: id,
                    project,
                    idea: idea.clone(),
                    version,
                },
            )
            .await?;
        }

        Ok(())
    }

    async fn unlink(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        idea: &IdeaLink,
    ) -> Result<(), StoreError> {
        let known: Option<String> = sqlx::query_scalar(EXISTS)
            .bind(id.to_string())
            .fetch_optional(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;
        if known.is_none() {
            return Err(StoreError::NotFound(id));
        }

        let unlinked = sqlx::query(UNLINK)
            .bind(id.to_string())
            .bind(idea.as_str())
            .execute(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;

        if unlinked.rows_affected() > 0 {
            let (version, project) = bumped(transaction, id).await?;
            self.enqueue_change(
                transaction,
                SceneChange::IdeaUnlinked {
                    scene: id,
                    project,
                    idea: idea.clone(),
                    version,
                },
            )
            .await?;
        }

        Ok(())
    }

    async fn unlink_everywhere(
        &self,
        transaction: &mut Transaction,
        idea: &IdeaLink,
    ) -> Result<(), StoreError> {
        sqlx::query(UNLINK_EVERYWHERE)
            .bind(idea.as_str())
            .execute(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;

        Ok(())
    }

    async fn in_project(
        &self,
        project: &ProjectLink,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, StoreError> {
        let found: Vec<String> = sqlx::query_scalar(IN_PROJECT)
            .bind(project.to_string())
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(StoreError::backend)?;

        found
            .iter()
            .map(|scene| scene.parse().map_err(StoreError::backend))
            .collect()
    }

    async fn ids_after(
        &self,
        after: Option<SceneId>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, StoreError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(StoreError::backend)?;

        found
            .iter()
            .map(|scene| scene.parse().map_err(StoreError::backend))
            .collect()
    }

    async fn count_in_project(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<usize, StoreError> {
        let held: i64 = sqlx::query_scalar(COUNT_IN_PROJECT)
            .bind(project.to_string())
            .fetch_one(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;

        usize::try_from(held).map_err(StoreError::backend)
    }

    async fn version_of(&self, id: SceneId) -> Result<u64, StoreError> {
        let version: Option<i64> = sqlx::query_scalar(VERSION_OF)
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(StoreError::backend)?;

        version
            .ok_or(StoreError::NotFound(id))
            .and_then(|version| u64::try_from(version).map_err(StoreError::backend))
    }

    async fn prose_version_of(&self, id: SceneId) -> Result<u64, StoreError> {
        let version: Option<i64> = sqlx::query_scalar(PROSE_VERSION_OF)
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(StoreError::backend)?;

        version
            .ok_or(StoreError::NotFound(id))
            .and_then(|version| u64::try_from(version).map_err(StoreError::backend))
    }

    async fn version_within(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
    ) -> Result<u64, StoreError> {
        let version: Option<i64> = sqlx::query_scalar(HELD_VERSION)
            .bind(id.to_string())
            .fetch_optional(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;

        version
            .ok_or(StoreError::NotFound(id))
            .and_then(|version| u64::try_from(version).map_err(StoreError::backend))
    }

    async fn untold(&self, at_most: usize) -> Result<Vec<SceneId>, StoreError> {
        let found: Vec<String> = sqlx::query_scalar(UNTOLD)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(StoreError::backend)?;

        found
            .iter()
            .map(|scene| scene.parse().map_err(StoreError::backend))
            .collect()
    }

    async fn delete(&self, transaction: &mut Transaction, id: SceneId) -> Result<(), StoreError> {
        let gone: Option<String> = sqlx::query_scalar(FORGET)
            .bind(id.to_string())
            .fetch_optional(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;
        let Some(project) = gone else {
            return Err(StoreError::NotFound(id));
        };
        sqlite::forget_published(transaction, &id.to_string(), KIND)
            .await
            .map_err(StoreError::backend)?;

        self.enqueue_change(
            transaction,
            SceneChange::Deleted {
                scene: id,
                project: ProjectLink::from(project),
            },
        )
        .await?;

        Ok(())
    }
    async fn trash(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
        until: OffsetDateTime,
        deleted_by: Option<&AccountId>,
    ) -> Result<OffsetDateTime, StoreError> {
        let held: Option<(String, String, Option<i64>)> = sqlx::query_as(TRASHED_HELD)
            .bind(id.to_string())
            .fetch_optional(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;
        let Some((project, title, kept)) = held else {
            return Err(StoreError::NotFound(id));
        };
        if let Some(kept) = kept {
            return stored_moment(id, kept);
        }
        let until = clock::in_microseconds(until);
        let version: i64 = sqlx::query_scalar(TRASH)
            .bind(id.to_string())
            .bind(until)
            .fetch_one(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;
        let until = stored_moment(id, until)?;

        self.enqueue_change(
            transaction,
            SceneChange::Trashed {
                scene: id,
                project: ProjectLink::from(project),
                title: SceneTitle::new(&title).map_err(StoreError::backend)?,
                until,
                deleted_by: deleted_by.cloned(),
                version: u64::try_from(version).expect("a version counts up from zero"),
            },
        )
        .await?;

        Ok(until)
    }

    async fn restore(
        &self,
        transaction: &mut Transaction,
        id: SceneId,
    ) -> Result<bool, StoreError> {
        let restored: Option<(String, i64)> = sqlx::query_as(RESTORE)
            .bind(id.to_string())
            .fetch_optional(connection(transaction)?)
            .await
            .map_err(StoreError::backend)?;
        let Some((project, version)) = restored else {
            self.trashed_until(Some(transaction), id).await?;
            return Ok(false);
        };

        self.enqueue_change(
            transaction,
            SceneChange::Restored {
                scene: id,
                project: ProjectLink::from(project),
                version: u64::try_from(version).expect("a version counts up from zero"),
            },
        )
        .await?;

        Ok(true)
    }

    async fn trashed_until(
        &self,
        within: Option<&mut Transaction>,
        id: SceneId,
    ) -> Result<Option<OffsetDateTime>, StoreError> {
        let query = sqlx::query_scalar(TRASHED_UNTIL).bind(id.to_string());
        let found: Option<Option<i64>> = match within {
            Some(transaction) => query.fetch_optional(connection(transaction)?).await,
            None => query.fetch_optional(&self.pool).await,
        }
        .map_err(StoreError::backend)?;

        found
            .ok_or(StoreError::NotFound(id))?
            .map(|kept| stored_moment(id, kept))
            .transpose()
    }
}

/// A moment as the store keeps it, or a failure for one no moment can be.
fn stored_moment(id: SceneId, microseconds: i64) -> Result<OffsetDateTime, StoreError> {
    clock::from_microseconds(microseconds).ok_or_else(|| {
        StoreError::Backend(
            format!("scene {id} stays in the trash until no moment there is").into(),
        )
    })
}
