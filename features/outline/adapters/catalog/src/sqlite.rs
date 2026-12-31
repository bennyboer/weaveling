use std::collections::HashSet;

use async_trait::async_trait;
use outline_core::{
    Attachment, CatalogError, OutlineCatalog, OutlineId, OutlineSummary, ProjectLink,
};
use sqlx::migrate::Migrator;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::Transaction;
use transactions::sqlite;

use crate::rows;

const REMEMBER: &str = "
    INSERT INTO outline_summaries (outline, project)
    SELECT ?1, ?2
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'outline' AND id = ?1)
    ON CONFLICT (outline) DO UPDATE SET project = excluded.project
";

const FORGET: &str = "DELETE FROM outline_summaries WHERE outline = ?1";

const IN_PROJECT: &str = "
    SELECT outline, project
    FROM outline_summaries
    WHERE project = ?1
    ORDER BY outline
";

const LET_GO_OF_EVERYTHING: &str = "DELETE FROM outline_attachments WHERE outline = ?1";

const HELD: &str = "
    SELECT attachment_type, attachment_id
    FROM outline_attachments
    WHERE outline = ?1
";

const LET_GO: &str = "
    DELETE FROM outline_attachments
    WHERE outline = ?1 AND attachment_type = ?2 AND attachment_id = ?3
";

const IDS_AFTER: &str = "
    SELECT outline FROM outline_summaries WHERE outline > ?1
    UNION
    SELECT outline FROM outline_attachments WHERE outline > ?1
    UNION
    SELECT outline FROM outline_index_versions WHERE outline > ?1
    UNION
    SELECT outline FROM outline_removals WHERE outline > ?1
    ORDER BY outline
    LIMIT ?2
";

const COUNT: &str = "
    SELECT count(*) FROM (
        SELECT outline FROM outline_summaries
        UNION
        SELECT outline FROM outline_attachments
        UNION
        SELECT outline FROM outline_index_versions
        UNION
        SELECT outline FROM outline_removals
    ) kept
";

const FORGET_INDEX_VERSION: &str = "DELETE FROM outline_index_versions WHERE outline = ?1";

const REMOVED_SINCE: &str = "
    INSERT INTO outline_removals (outline, since)
    VALUES (?1, ?2)
    ON CONFLICT (outline) DO UPDATE SET since = excluded.since
";

const FORGET_REMOVALS: &str = "DELETE FROM outline_removals WHERE outline = ?1";

const REMOVED_BY: &str = "
    SELECT outline
    FROM outline_removals
    WHERE since <= ?1
    ORDER BY since, outline
    LIMIT ?2
";

const INDEXED_AS_OF: &str = "
    INSERT INTO outline_index_versions (outline, version)
    VALUES (?1, ?2)
    ON CONFLICT (outline) DO UPDATE
    SET version = excluded.version
    WHERE outline_index_versions.version <= excluded.version
";

const HOLD: &str = "
    INSERT INTO outline_attachments (outline, attachment_type, attachment_id)
    VALUES (?1, ?2, ?3)
    ON CONFLICT DO NOTHING
";

const HOLDING: &str = "
    SELECT outline
    FROM outline_attachments
    WHERE attachment_type = ?1 AND attachment_id = ?2
    ORDER BY outline
";

const HELD_THOUGH_TOMBSTONED: &str = "
    SELECT held.attachment_type, held.attachment_id
    FROM outline_attachments held
    JOIN tombstones tombstone
        ON tombstone.kind = held.attachment_type
        AND tombstone.id = held.attachment_id
    WHERE held.outline = ?1
    ORDER BY held.attachment_id, held.attachment_type
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/sqlite")
}

pub struct SqliteOutlineCatalog {
    pool: SqlitePool,
    tombstones: SqliteTombstones,
}

impl SqliteOutlineCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            tombstones: SqliteTombstones::new(pool.clone()),
            pool,
        }
    }
}

#[async_trait]
impl OutlineCatalog for SqliteOutlineCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &OutlineSummary,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(summary.project.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        outline: &OutlineId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(
                transaction,
                crate::OUTLINE_TOMBSTONE_KIND,
                &outline.to_string(),
                at,
            )
            .await
            .map_err(CatalogError::backend)?;

        sqlx::query(FORGET)
            .bind(outline.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        sqlx::query(LET_GO_OF_EVERYTHING)
            .bind(outline.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        sqlx::query(FORGET_REMOVALS)
            .bind(outline.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<OutlineSummary>, CatalogError> {
        let found = sqlx::query(IN_PROJECT)
            .bind(project.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|row| {
                let outline: String = row.try_get("outline").map_err(CatalogError::backend)?;
                let project: String = row.try_get("project").map_err(CatalogError::backend)?;

                Ok(OutlineSummary {
                    id: outline.parse().map_err(CatalogError::backend)?,
                    project: ProjectLink::from(project.as_str()),
                })
            })
            .collect()
    }

    async fn ids_after(
        &self,
        after: Option<OutlineId>,
        at_most: usize,
    ) -> Result<Vec<OutlineId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|outline| outline.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }

    async fn holds(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        version: u64,
        attachments: &[Attachment],
    ) -> Result<(), CatalogError> {
        let newer = sqlx::query(INDEXED_AS_OF)
            .bind(outline.to_string())
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        if newer.rows_affected() == 0 {
            return Ok(());
        }

        let before: HashSet<(String, String)> = sqlx::query(HELD)
            .bind(outline.to_string())
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
            .collect::<Result<_, sqlx::Error>>()
            .map_err(CatalogError::backend)?;
        let after: HashSet<(String, String)> = attachments
            .iter()
            .map(|attachment| {
                (
                    rows::attachment_type_of(attachment).to_owned(),
                    attachment.to_string(),
                )
            })
            .collect();

        for (attachment_type, id) in before.difference(&after) {
            sqlx::query(LET_GO)
                .bind(outline.to_string())
                .bind(attachment_type)
                .bind(id)
                .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;
        }
        for (attachment_type, id) in after.difference(&before) {
            sqlx::query(HOLD)
                .bind(outline.to_string())
                .bind(attachment_type)
                .bind(id)
                .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;
        }

        Ok(())
    }

    async fn outlines_holding(
        &self,
        transaction: &mut Transaction,
        attachment: &Attachment,
    ) -> Result<Vec<OutlineId>, CatalogError> {
        let found = sqlx::query(HOLDING)
            .bind(rows::attachment_type_of(attachment))
            .bind(attachment.to_string())
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|row| {
                let outline: String = row.try_get("outline").map_err(CatalogError::backend)?;

                outline.parse().map_err(CatalogError::backend)
            })
            .collect()
    }

    async fn lay_tombstone(
        &self,
        transaction: &mut Transaction,
        attachment: &Attachment,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(
                transaction,
                crate::tombstone_kind_of(attachment),
                attachment.as_str(),
                at,
            )
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn held_though_tombstoned(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
    ) -> Result<Vec<Attachment>, CatalogError> {
        let found = sqlx::query(HELD_THOUGH_TOMBSTONED)
            .bind(outline.to_string())
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|row| {
                let attachment_type: String = row
                    .try_get("attachment_type")
                    .map_err(CatalogError::backend)?;
                let attachment_id: String = row
                    .try_get("attachment_id")
                    .map_err(CatalogError::backend)?;

                rows::attachment_from(&attachment_type, &attachment_id)
            })
            .collect()
    }

    async fn removed_since(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        since: Option<OffsetDateTime>,
    ) -> Result<(), CatalogError> {
        let connection = sqlite::connection(transaction).map_err(CatalogError::backend)?;
        match since {
            Some(since) => sqlx::query(REMOVED_SINCE)
                .bind(outline.to_string())
                .bind(clock::in_microseconds(since))
                .execute(connection)
                .await
                .map_err(CatalogError::backend)?,
            None => sqlx::query(FORGET_REMOVALS)
                .bind(outline.to_string())
                .execute(connection)
                .await
                .map_err(CatalogError::backend)?,
        };

        Ok(())
    }

    async fn removed_by(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<OutlineId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(REMOVED_BY)
            .bind(clock::in_microseconds(by))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|outline| outline.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn forget_index_version(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_INDEX_VERSION)
            .bind(outline.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}
