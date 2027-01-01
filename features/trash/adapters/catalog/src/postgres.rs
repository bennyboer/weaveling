use async_trait::async_trait;
use eventsourcing::AccountId;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{Error, PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;
use transactions::postgres;
use trash_core::{After, CatalogError, Kind, Listed, ProjectLink, TrashList, Within};

const NOTE: &str = "
    INSERT INTO trash_list (kind, id, project, version, title, deleted_by, trashed_at, kept_until,
                            private, taken_along, within_kind, within_id)
    SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = $1 AND id = $2)
    ON CONFLICT (kind, id) DO UPDATE
    SET project = excluded.project, version = excluded.version, title = excluded.title,
        deleted_by = excluded.deleted_by, trashed_at = excluded.trashed_at, kept_until = excluded.kept_until,
        private = excluded.private, taken_along = excluded.taken_along,
        within_kind = excluded.within_kind, within_id = excluded.within_id
    WHERE trash_list.version < excluded.version
";

const FORGET: &str = "DELETE FROM trash_list WHERE kind = $1 AND id = $2";

const IN_PROJECT: &str = "
    SELECT kind, id, project, title, deleted_by, trashed_at, kept_until, private, taken_along, within_kind, within_id
    FROM trash_list
    WHERE project = $1 AND trashed_at IS NOT NULL
    AND (private IS NOT TRUE OR deleted_by IS NOT DISTINCT FROM CAST($6 AS TEXT))
    AND (
        CAST($2 AS BIGINT) IS NULL
        OR trashed_at < $2
        OR (trashed_at = $2 AND (kind > $3 OR (kind = $3 AND id > $4)))
    )
    ORDER BY trashed_at DESC, kind, id
    LIMIT $5
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

pub struct PostgresTrashList {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresTrashList {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
    }
}

fn in_column(version: u64) -> i64 {
    i64::try_from(version).expect("a version fits a signed 64-bit column")
}

fn moment(row: &PgRow, column: &str) -> Result<OffsetDateTime, CatalogError> {
    let stored: i64 = row.try_get(column).map_err(CatalogError::backend)?;

    clock::from_microseconds(stored)
        .ok_or_else(|| CatalogError::backend(Error::Decode("a moment out of range".into())))
}

fn listed_from(row: &PgRow) -> Result<Listed, CatalogError> {
    let kind: String = row.try_get("kind").map_err(CatalogError::backend)?;
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let taken_along: Option<i64> = row.try_get("taken_along").map_err(CatalogError::backend)?;

    Ok(Listed {
        kind: Kind::named(&kind).ok_or_else(|| {
            CatalogError::backend(Error::Decode(
                format!("{kind} is no kind of thing in the trash").into(),
            ))
        })?,
        id: row.try_get("id").map_err(CatalogError::backend)?,
        project: ProjectLink::from(project),
        title: row.try_get("title").map_err(CatalogError::backend)?,
        deleted_by: row
            .try_get::<Option<String>, _>("deleted_by")
            .map_err(CatalogError::backend)?
            .map(AccountId::from),
        trashed_at: moment(row, "trashed_at")?,
        until: moment(row, "kept_until")?,
        private: row
            .try_get::<Option<bool>, _>("private")
            .map_err(CatalogError::backend)?
            .unwrap_or_default(),
        taken_along: u32::try_from(taken_along.unwrap_or_default())
            .map_err(CatalogError::backend)?,
        within: within_from(row)?,
    })
}

fn within_from(row: &PgRow) -> Result<Option<Within>, CatalogError> {
    let kind: Option<String> = row.try_get("within_kind").map_err(CatalogError::backend)?;
    let id: Option<String> = row.try_get("within_id").map_err(CatalogError::backend)?;

    Ok(kind.zip(id).map(|(kind, id)| Within { kind, id }))
}

impl PostgresTrashList {
    async fn note(
        &self,
        transaction: &mut Transaction,
        kind: Kind,
        id: &str,
        project: &ProjectLink,
        version: u64,
        listed: Option<&Listed>,
    ) -> Result<(), CatalogError> {
        let within = listed.and_then(|listed| listed.within.as_ref());
        sqlx::query(NOTE)
            .bind(kind.as_str())
            .bind(id)
            .bind(project.as_str())
            .bind(in_column(version))
            .bind(listed.map(|listed| listed.title.as_str()))
            .bind(
                listed
                    .and_then(|listed| listed.deleted_by.as_ref())
                    .map(AccountId::as_str),
            )
            .bind(listed.map(|listed| clock::in_microseconds(listed.trashed_at)))
            .bind(listed.map(|listed| clock::in_microseconds(listed.until)))
            .bind(listed.map(|listed| listed.private))
            .bind(listed.map(|listed| i64::from(listed.taken_along)))
            .bind(within.map(|within| within.kind.as_str()))
            .bind(within.map(|within| within.id.as_str()))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}

#[async_trait]
impl TrashList for PostgresTrashList {
    async fn put_in(
        &self,
        transaction: &mut Transaction,
        listed: &Listed,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.note(
            transaction,
            listed.kind,
            &listed.id,
            &listed.project,
            version,
            Some(listed),
        )
        .await
    }

    async fn take_out(
        &self,
        transaction: &mut Transaction,
        kind: Kind,
        id: &str,
        project: &ProjectLink,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.note(transaction, kind, id, project, version, None)
            .await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        kind: Kind,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, kind.as_str(), id, at)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(kind.as_str())
            .bind(id)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn in_project(
        &self,
        project: &ProjectLink,
        viewer: Option<&AccountId>,
        after: Option<&After>,
        at_most: usize,
    ) -> Result<Vec<Listed>, CatalogError> {
        sqlx::query(IN_PROJECT)
            .bind(project.as_str())
            .bind(after.map(|after| clock::in_microseconds(after.trashed_at)))
            .bind(after.map(|after| after.kind.as_str()))
            .bind(after.map(|after| after.id.as_str()))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .bind(viewer.map(AccountId::as_str))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(listed_from)
            .collect()
    }
}
