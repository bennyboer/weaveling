use async_trait::async_trait;
use guests_core::{CatalogError, KnownSubject, ProjectLink, Subject, SubjectCatalog};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transacting::Transaction;
use transacting::postgres;

use crate::kept;

const KEEP_SUBJECT: &str = "
    INSERT INTO subjects (subject_kind, subject_id, project, open_until, version)
    SELECT $1, $2, $3, $4, $5
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = $6 AND id = $2)
    ON CONFLICT (subject_kind, subject_id) DO UPDATE
    SET project    = EXCLUDED.project,
        open_until = EXCLUDED.open_until,
        version    = EXCLUDED.version
    WHERE subjects.version < EXCLUDED.version
";

const FORGET_SUBJECT: &str = "DELETE FROM subjects WHERE subject_kind = $1 AND subject_id = $2";

const FORGET_SUBJECT_NAME: &str =
    "DELETE FROM subject_names WHERE subject_kind = $1 AND subject_id = $2";

const KEEP_SUBJECT_NAME: &str = "
    INSERT INTO subject_names (subject_kind, subject_id, name, version)
    SELECT $1, $2, $3, $4
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = $5 AND id = $2)
    ON CONFLICT (subject_kind, subject_id) DO UPDATE
    SET name    = EXCLUDED.name,
        version = EXCLUDED.version
    WHERE subject_names.version < EXCLUDED.version
";

const SUBJECT_NAME: &str =
    "SELECT name FROM subject_names WHERE subject_kind = $1 AND subject_id = $2";

const KNOWN_SUBJECT: &str =
    "SELECT project, open_until FROM subjects WHERE subject_kind = $1 AND subject_id = $2";

const CLOSED_BEFORE: &str = "
    SELECT subject_kind, subject_id FROM subjects
    WHERE open_until < $1
    ORDER BY subject_kind, subject_id
";

/// The subjects heard of, on PostgreSQL, with a tombstone for each one gone among the feature's own.
pub struct PostgresSubjectCatalog {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresSubjectCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
    }
}

#[async_trait]
impl SubjectCatalog for PostgresSubjectCatalog {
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
            .bind(known.open_until.map(clock::in_microseconds))
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .bind(crate::tombstone_kinds::of_subject(subject).0)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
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
        let connection = postgres::connection(transaction).map_err(CatalogError::backend)?;
        for forgetting in [FORGET_SUBJECT, FORGET_SUBJECT_NAME] {
            sqlx::query(forgetting)
                .bind(kind)
                .bind(id)
                .execute(&mut *connection)
                .await
                .map_err(CatalogError::backend)?;
        }
        let (kind, id) = crate::tombstone_kinds::of_subject(subject);

        self.tombstones
            .lay(transaction, kind, id, at)
            .await
            .map_err(CatalogError::backend)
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
                    open_until: kept::to_optional_moment(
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
            .bind(crate::tombstone_kinds::of_subject(subject).0)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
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
            .fetch_optional(postgres::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)
    }

    async fn closed_before(&self, before: OffsetDateTime) -> Result<Vec<Subject>, CatalogError> {
        sqlx::query(CLOSED_BEFORE)
            .bind(clock::in_microseconds(before))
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
}
