use async_trait::async_trait;
use clock::text;
use guests_core::{CatalogError, KnownSubject, ProjectLink, Subject, SubjectCatalog};
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::kept;

const KEEP_SUBJECT: &str = "
    INSERT INTO subjects (subject_kind, subject_id, project, open_until, version)
    SELECT ?1, ?2, ?3, ?4, ?5
    WHERE NOT EXISTS (
        SELECT 1 FROM subject_tombstones WHERE subject_kind = ?1 AND subject_id = ?2
    )
    ON CONFLICT (subject_kind, subject_id) DO UPDATE
    SET project    = excluded.project,
        open_until = excluded.open_until,
        version    = excluded.version
    WHERE subjects.version < excluded.version
";

const FORGET_SUBJECT: &str = "DELETE FROM subjects WHERE subject_kind = ?1 AND subject_id = ?2";

const LAY_SUBJECT_TOMBSTONE: &str = "
    INSERT INTO subject_tombstones (subject_kind, subject_id, laid_at) VALUES (?1, ?2, ?3)
    ON CONFLICT DO NOTHING
";

const FORGET_SUBJECT_NAME: &str =
    "DELETE FROM subject_names WHERE subject_kind = ?1 AND subject_id = ?2";

const KEEP_SUBJECT_NAME: &str = "
    INSERT INTO subject_names (subject_kind, subject_id, name, version)
    SELECT ?1, ?2, ?3, ?4
    WHERE NOT EXISTS (
        SELECT 1 FROM subject_tombstones WHERE subject_kind = ?1 AND subject_id = ?2
    )
    ON CONFLICT (subject_kind, subject_id) DO UPDATE
    SET name    = excluded.name,
        version = excluded.version
    WHERE subject_names.version < excluded.version
";

const SUBJECT_NAME: &str =
    "SELECT name FROM subject_names WHERE subject_kind = ?1 AND subject_id = ?2";

const KNOWN_SUBJECT: &str =
    "SELECT project, open_until FROM subjects WHERE subject_kind = ?1 AND subject_id = ?2";

const CLOSED_BEFORE: &str = "
    SELECT subject_kind, subject_id FROM subjects
    WHERE open_until < ?1
    ORDER BY subject_kind, subject_id
";

const FORGET_OLD_SUBJECT_TOMBSTONES: &str = "
    DELETE FROM subject_tombstones WHERE (subject_kind, subject_id) IN (
        SELECT subject_kind, subject_id FROM subject_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, subject_kind, subject_id
        LIMIT ?2
    )
";

/// The subjects heard of, on SQLite, with a tombstone for each one gone.
pub struct SqliteSubjectCatalog {
    pool: SqlitePool,
}

impl SqliteSubjectCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SubjectCatalog for SqliteSubjectCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        known: &KnownSubject,
        version: u64,
    ) -> Result<(), CatalogError> {
        let (kind, id) = kept::subjects::to_subject_columns(subject);
        sqlx::query(KEEP_SUBJECT)
            .bind(kind)
            .bind(id)
            .bind(known.project.as_str())
            .bind(known.open_until.map(text::to_text))
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let (kind, id) = kept::subjects::to_subject_columns(subject);
        let connection = sqlite::connection(transaction).map_err(CatalogError::backend)?;
        for forgetting in [FORGET_SUBJECT, FORGET_SUBJECT_NAME] {
            sqlx::query(forgetting)
                .bind(kind)
                .bind(id)
                .execute(&mut *connection)
                .await
                .map_err(CatalogError::backend)?;
        }
        sqlx::query(LAY_SUBJECT_TOMBSTONE)
            .bind(kind)
            .bind(id)
            .bind(text::to_text(at))
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn known(&self, subject: &Subject) -> Result<Option<KnownSubject>, CatalogError> {
        let (kind, id) = kept::subjects::to_subject_columns(subject);

        sqlx::query(KNOWN_SUBJECT)
            .bind(kind)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .map(|row| {
                let project: String = row.try_get("project").map_err(CatalogError::backend)?;

                Ok(KnownSubject {
                    project: ProjectLink::from(project.as_str()),
                    open_until: crate::sqlite::to_optional_moment(
                        row.try_get("open_until").map_err(CatalogError::backend)?,
                    )?,
                })
            })
            .transpose()
    }

    async fn keep_name(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        let (kind, id) = kept::subjects::to_subject_columns(subject);
        sqlx::query(KEEP_SUBJECT_NAME)
            .bind(kind)
            .bind(id)
            .bind(name)
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn name_of(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
    ) -> Result<Option<String>, CatalogError> {
        let (kind, id) = kept::subjects::to_subject_columns(subject);

        sqlx::query_scalar::<_, String>(SUBJECT_NAME)
            .bind(kind)
            .bind(id)
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)
    }

    async fn closed_before(&self, before: OffsetDateTime) -> Result<Vec<Subject>, CatalogError> {
        sqlx::query(CLOSED_BEFORE)
            .bind(text::to_text(before))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let kind: String = row.try_get("subject_kind").map_err(CatalogError::backend)?;
                let id: String = row.try_get("subject_id").map_err(CatalogError::backend)?;

                kept::subjects::to_subject(&kind, &id)
            })
            .collect()
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_SUBJECT_TOMBSTONES)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}
