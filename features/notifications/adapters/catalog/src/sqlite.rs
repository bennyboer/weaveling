use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use notifications_core::{
    CatalogError, Channel, Gone, GuestLink, NoticeCatalog, NoticeId, NoticeSummary, ProjectLink,
    Subject,
};
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::types::Json;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::sqlite;

use crate::kept;
use crate::kept::{KeptAbout, KeptChannel};

const REMEMBER: &str = "
    INSERT INTO notices (
        notice, version, account, project, subject_kind, subject_id, about, channels, noted_at,
        dismissed_at, guest
    )
    SELECT ?1, ?2, ?3, ?4, ?8, ?9, ?5, ?10, ?6, ?7, ?11
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'notice' AND id = ?1)
    ON CONFLICT (notice) DO UPDATE
    SET version   = excluded.version,
        account   = excluded.account,
        project   = excluded.project,
        subject_kind = excluded.subject_kind,
        subject_id   = excluded.subject_id,
        guest        = excluded.guest,
        about     = excluded.about,
        channels  = excluded.channels,
        noted_at  = excluded.noted_at,
        dismissed_at = excluded.dismissed_at
    WHERE notices.version <= excluded.version
";

const OPEN_FOR: &str = "
    SELECT notice, version, account, project, subject_kind, subject_id, about, channels, noted_at,
        dismissed_at
    FROM notices
    WHERE account = ?1 AND dismissed_at IS NULL
      AND EXISTS (SELECT 1 FROM json_each(channels) WHERE value = ?2)
      AND (project IS NULL OR project NOT IN (SELECT id FROM tombstones WHERE kind = 'project'))
    ORDER BY noted_at DESC, notice DESC
    LIMIT ?3
";

const COUNT_OPEN_FOR: &str = "
    SELECT COUNT(*)
    FROM notices
    WHERE account = ?1 AND dismissed_at IS NULL
      AND EXISTS (SELECT 1 FROM json_each(channels) WHERE value = ?2)
      AND (project IS NULL OR project NOT IN (SELECT id FROM tombstones WHERE kind = 'project'))
";

const IDS_AFTER: &str = "SELECT notice FROM notices WHERE notice > ?1 ORDER BY notice LIMIT ?2";

const COUNT: &str = "SELECT count(*) FROM notices";

const NOTICES_OF: &str = "SELECT notice FROM notices WHERE account = ?1 ORDER BY notice";

const NOTICES_ABOUT: &str = "
    SELECT notice FROM notices WHERE subject_kind = ?1 AND subject_id = ?2 ORDER BY notice
";

const NOTICES_OF_GUEST: &str = "SELECT notice FROM notices WHERE guest = ?1 ORDER BY notice";

const ACCOUNTS_NOTICED_ABOUT: &str = "
    SELECT DISTINCT account
    FROM notices
    WHERE account IS NOT NULL AND project = ?1 AND dismissed_at IS NULL
    ORDER BY account
";

const DUE_FOR_FORGETTING: &str = "
    SELECT notice
    FROM notices
    WHERE dismissed_at < ?1
       OR (dismissed_at IS NULL AND noted_at < ?2)
       OR project IN (SELECT id FROM tombstones WHERE kind = 'project')
    ORDER BY notice
    LIMIT ?3
";

const FORGET: &str = "DELETE FROM notices WHERE notice = ?1";

const REMEMBER_CLAIM: &str = "
    INSERT INTO delivery_claims (notice, channel, claimed_at)
    VALUES (?1, ?2, ?3)
    ON CONFLICT DO NOTHING
";

const FORGET_CLAIM: &str = "DELETE FROM delivery_claims WHERE notice = ?1 AND channel = ?2";

const FORGET_CLAIMS_OF: &str = "DELETE FROM delivery_claims WHERE notice = ?1";

const CLAIMED_BEFORE: &str = "
    SELECT notice, channel
    FROM delivery_claims
    WHERE claimed_at < ?1
    ORDER BY claimed_at, notice, channel
    LIMIT ?2
";

const LAY_NOTICE_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('notice', ?1, ?2)
    ON CONFLICT DO NOTHING
";

const LAY_SUBJECT_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES (?1, ?2, ?3)
    ON CONFLICT DO NOTHING
";

const HAS_SUBJECT_TOMBSTONE: &str = "
    SELECT EXISTS (SELECT 1 FROM tombstones WHERE kind = ?1 AND id = ?2)
";

const LEDGER: &str = "_sqlx_migrations_notices";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

pub struct SqliteNoticeCatalog {
    pool: SqlitePool,
}

impl SqliteNoticeCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn to_summary(row: &SqliteRow) -> Result<NoticeSummary, CatalogError> {
    let id: String = row.try_get("notice").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let noted_at: i64 = row.try_get("noted_at").map_err(CatalogError::backend)?;

    Ok(NoticeSummary {
        id: id
            .parse::<NoticeId>()
            .map_err(|_| kept::unreadable(format!("{id:?} is no notice")))?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        account: row
            .try_get::<Option<String>, _>("account")
            .map_err(CatalogError::backend)?
            .map(AccountId::from),
        about: kept::read(
            row.try_get("project").map_err(CatalogError::backend)?,
            (
                row.try_get("subject_kind").map_err(CatalogError::backend)?,
                row.try_get("subject_id").map_err(CatalogError::backend)?,
            ),
            row.try_get::<Json<KeptAbout>, _>("about")
                .map_err(CatalogError::backend)?
                .0,
        )?,
        channels: kept::to_channels(
            row.try_get::<Json<Vec<KeptChannel>>, _>("channels")
                .map_err(CatalogError::backend)?
                .0,
        ),
        noted_at: kept::moment(noted_at)?,
        dismissed_at: row
            .try_get::<Option<i64>, _>("dismissed_at")
            .map_err(CatalogError::backend)?
            .map(kept::moment)
            .transpose()?,
    })
}

#[async_trait]
impl NoticeCatalog for SqliteNoticeCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &NoticeSummary,
    ) -> Result<(), CatalogError> {
        let subject = kept::subject_of(&summary.about);
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(CatalogError::backend)?)
            .bind(summary.account.as_ref().map(ToString::to_string))
            .bind(kept::project_of(&summary.about))
            .bind(Json(kept::to_kept_about(&summary.about)))
            .bind(clock::in_microseconds(summary.noted_at))
            .bind(summary.dismissed_at.map(clock::in_microseconds))
            .bind(subject.0)
            .bind(subject.1)
            .bind(Json(kept::to_kept_channels(&summary.channels)))
            .bind(summary.about.guest().map(ToString::to_string))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn open_for(
        &self,
        account: &AccountId,
        channel: Channel,
        at_most: u64,
    ) -> Result<Vec<NoticeSummary>, CatalogError> {
        sqlx::query(OPEN_FOR)
            .bind(account.to_string())
            .bind(kept::to_channel_name(channel))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_summary)
            .collect()
    }

    async fn count_open_for(
        &self,
        account: &AccountId,
        channel: Channel,
    ) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT_OPEN_FOR)
            .bind(account.to_string())
            .bind(kept::to_channel_name(channel))
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(u64::try_from(counted).unwrap_or_default())
    }

    async fn notices_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        sqlx::query_scalar::<_, String>(NOTICES_OF)
            .bind(account.to_string())
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .into_iter()
            .map(|id| {
                id.parse::<NoticeId>()
                    .map_err(|_| kept::unreadable(format!("{id:?} is no notice")))
            })
            .collect()
    }

    async fn notices_about(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        let (kind, id) = kept::subject_columns(subject);
        sqlx::query_scalar::<_, String>(NOTICES_ABOUT)
            .bind(kind)
            .bind(id)
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .into_iter()
            .map(|id| {
                id.parse::<NoticeId>()
                    .map_err(|_| kept::unreadable(format!("{id:?} is no notice")))
            })
            .collect()
    }

    async fn notices_of_guest(
        &self,
        transaction: &mut Transaction,
        guest: &GuestLink,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        sqlx::query_scalar::<_, String>(NOTICES_OF_GUEST)
            .bind(guest.as_str())
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .into_iter()
            .map(|id| {
                id.parse::<NoticeId>()
                    .map_err(|_| kept::unreadable(format!("{id:?} is no notice")))
            })
            .collect()
    }

    async fn accounts_noticed_about(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<Vec<AccountId>, CatalogError> {
        Ok(sqlx::query_scalar::<_, String>(ACCOUNTS_NOTICED_ABOUT)
            .bind(project.to_string())
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .into_iter()
            .map(AccountId::from)
            .collect())
    }

    async fn due_for_forgetting(
        &self,
        dismissed_before: OffsetDateTime,
        noted_before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        sqlx::query_scalar::<_, String>(DUE_FOR_FORGETTING)
            .bind(clock::in_microseconds(dismissed_before))
            .bind(clock::in_microseconds(noted_before))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .into_iter()
            .map(|id| {
                id.parse::<NoticeId>()
                    .map_err(|_| kept::unreadable(format!("{id:?} is no notice")))
            })
            .collect()
    }

    async fn ids_after(
        &self,
        after: Option<NoticeId>,
        at_most: usize,
    ) -> Result<Vec<NoticeId>, CatalogError> {
        sqlx::query_scalar::<_, String>(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .into_iter()
            .map(|id| {
                id.parse::<NoticeId>()
                    .map_err(|_| kept::unreadable(format!("{id:?} is no notice")))
            })
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_NOTICE_TOMBSTONE)
            .bind(notice.to_string())
            .bind(clock::in_microseconds(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(notice.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_CLAIMS_OF)
            .bind(notice.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn remember_claim(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        channel: Channel,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_CLAIM)
            .bind(notice.to_string())
            .bind(kept::to_channel_name(channel))
            .bind(clock::in_microseconds(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_claim(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        channel: Channel,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_CLAIM)
            .bind(notice.to_string())
            .bind(kept::to_channel_name(channel))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn claimed_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<(NoticeId, Channel)>, CatalogError> {
        sqlx::query_as::<_, (String, String)>(CLAIMED_BEFORE)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .into_iter()
            .map(|(notice, channel)| {
                let notice = notice
                    .parse::<NoticeId>()
                    .map_err(|_| kept::unreadable(format!("{notice:?} is no notice")))?;

                Ok((notice, kept::to_channel(&channel)?))
            })
            .collect()
    }
    async fn lay_tombstone_of(
        &self,
        transaction: &mut Transaction,
        gone: &Gone,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        crate::sqlite::lay_gone(transaction, gone, at).await
    }

    async fn has_tombstone_of(
        &self,
        within: Option<&mut Transaction>,
        gone: &Gone,
    ) -> Result<bool, CatalogError> {
        crate::sqlite::is_gone(within, &self.pool, gone).await
    }
}

/// Lays the tombstone of what is gone.
async fn lay_gone(
    transaction: &mut Transaction,
    gone: &Gone,
    at: OffsetDateTime,
) -> Result<(), CatalogError> {
    let (kind, id) = kept::columns_of(gone);
    sqlx::query(LAY_SUBJECT_TOMBSTONE)
        .bind(kind)
        .bind(id)
        .bind(clock::in_microseconds(at))
        .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
        .await
        .map_err(CatalogError::backend)?;

    Ok(())
}

/// Whether what is gone has a tombstone.
async fn is_gone(
    within: Option<&mut Transaction>,
    pool: &SqlitePool,
    gone: &Gone,
) -> Result<bool, CatalogError> {
    let (kind, id) = kept::columns_of(gone);
    sqlx::query_scalar(HAS_SUBJECT_TOMBSTONE)
        .bind(kind)
        .bind(id)
        .fetch_one(sqlite::reader(within, pool).map_err(CatalogError::backend)?)
        .await
        .map_err(CatalogError::backend)
}
