use async_trait::async_trait;
use clock::text;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use notifications_core::{
    CatalogError, Channel, GuestLink, NoticeCatalog, NoticeId, NoticeSummary, Person, ProjectLink,
    ProjectName, SpokenLanguage, Subject,
};
use speech::Language;
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::types::Json;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::kept;
use crate::kept::{KeptAbout, KeptChannel};

const REMEMBER: &str = "
    INSERT INTO notices (
        notice, version, account, project, subject_kind, subject_id, about, channels, noted_at,
        dismissed_at, guest
    )
    SELECT ?1, ?2, ?3, ?4, ?8, ?9, ?5, ?10, ?6, ?7, ?11
    WHERE NOT EXISTS (SELECT 1 FROM notice_tombstones WHERE notice = ?1)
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
    WHERE notices.version < excluded.version
";

const OPEN_FOR: &str = "
    SELECT notice, version, account, project, subject_kind, subject_id, about, channels, noted_at,
        dismissed_at
    FROM notices
    WHERE account = ?1 AND dismissed_at IS NULL
      AND EXISTS (SELECT 1 FROM json_each(channels) WHERE value = ?2)
      AND (project IS NULL OR project NOT IN (SELECT project FROM project_tombstones))
    ORDER BY noted_at DESC, notice DESC
    LIMIT ?3
";

const COUNT_OPEN_FOR: &str = "
    SELECT COUNT(*)
    FROM notices
    WHERE account = ?1 AND dismissed_at IS NULL
      AND EXISTS (SELECT 1 FROM json_each(channels) WHERE value = ?2)
      AND (project IS NULL OR project NOT IN (SELECT project FROM project_tombstones))
";

const FORGET_OTHERS_AT_ADDRESS: &str = "DELETE FROM people WHERE email = ?1 AND account <> ?2";

const REMEMBER_PERSON: &str = "
    INSERT INTO people (account, name, email)
    VALUES (?1, ?2, ?3)
    ON CONFLICT (account) DO UPDATE
    SET name = excluded.name, email = excluded.email
";

const PEOPLE: &str = "
    SELECT account, name, email
    FROM people
    WHERE account IN (SELECT value FROM json_each(?1))
    ORDER BY account
";

const FORGET_PERSON: &str = "DELETE FROM people WHERE account = ?1";

const REMEMBER_LANGUAGE: &str = "
    INSERT INTO account_languages (account, version, language)
    VALUES (?1, ?2, ?3)
    ON CONFLICT (account) DO UPDATE
    SET version  = excluded.version,
        language = excluded.language
    WHERE account_languages.version < excluded.version
";

const LANGUAGE_OF: &str = "SELECT language FROM account_languages WHERE account = ?1";

const FORGET_LANGUAGE: &str = "DELETE FROM account_languages WHERE account = ?1";

const ACCOUNT_AT: &str = "SELECT account FROM people WHERE email = ?1";

const NOTICES_OF: &str = "SELECT notice FROM notices WHERE account = ?1 ORDER BY notice";

const NOTICES_ABOUT: &str = "
    SELECT notice FROM notices WHERE subject_kind = ?1 AND subject_id = ?2 ORDER BY notice
";

const NOTICES_OF_GUEST: &str = "SELECT notice FROM notices WHERE guest = ?1 ORDER BY notice";

const REMEMBER_PROJECT_NAME: &str = "
    INSERT INTO project_names (project, version, name)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (SELECT 1 FROM project_tombstones WHERE project = ?1)
    ON CONFLICT (project) DO UPDATE
    SET version = excluded.version,
        name    = excluded.name
    WHERE project_names.version < excluded.version
";

const PROJECT_NAMES: &str = "
    SELECT project, version, name
    FROM project_names
    WHERE project IN (SELECT value FROM json_each(?1))
    ORDER BY project
";

const LAY_PROJECT_TOMBSTONE: &str =
    "INSERT INTO project_tombstones (project, laid_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING";

const FORGET_PROJECT_NAME: &str = "DELETE FROM project_names WHERE project = ?1";

const HAS_PROJECT_TOMBSTONE: &str =
    "SELECT EXISTS (SELECT 1 FROM project_tombstones WHERE project = ?1)";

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
       OR project IN (SELECT project FROM project_tombstones)
    ORDER BY notice
    LIMIT ?3
";

const FORGET: &str = "DELETE FROM notices WHERE notice = ?1";

const LAY_NOTICE_TOMBSTONE: &str =
    "INSERT INTO notice_tombstones (notice, laid_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING";

const FORGET_OLD_NOTICE_TOMBSTONES: &str = "
    DELETE FROM notice_tombstones WHERE notice IN (
        SELECT notice FROM notice_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, notice
        LIMIT ?2
    )
";

const FORGET_OLD_PROJECT_TOMBSTONES: &str = "
    DELETE FROM project_tombstones WHERE project IN (
        SELECT project FROM project_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, project
        LIMIT ?2
    )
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
    let noted_at: String = row.try_get("noted_at").map_err(CatalogError::backend)?;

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
        noted_at: text::read(&noted_at)
            .ok_or_else(|| kept::unreadable(format!("{noted_at:?} is no moment")))?,
        dismissed_at: row
            .try_get::<Option<String>, _>("dismissed_at")
            .map_err(CatalogError::backend)?
            .map(|written| {
                text::read(&written)
                    .ok_or_else(|| kept::unreadable(format!("{written:?} is no moment")))
            })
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
            .bind(text::to_text(summary.noted_at))
            .bind(summary.dismissed_at.map(text::to_text))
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

    async fn remember_person(
        &self,
        transaction: &mut Transaction,
        person: &Person,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_OTHERS_AT_ADDRESS)
            .bind(person.email.as_str())
            .bind(person.account.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(REMEMBER_PERSON)
            .bind(person.account.to_string())
            .bind(&person.name)
            .bind(person.email.as_str())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn people(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<Vec<Person>, CatalogError> {
        sqlx::query(PEOPLE)
            .bind(Json(
                accounts.iter().map(ToString::to_string).collect::<Vec<_>>(),
            ))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_person)
            .collect()
    }

    async fn account_at(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, CatalogError> {
        Ok(sqlx::query_scalar::<_, String>(ACCOUNT_AT)
            .bind(email.as_str())
            .fetch_optional(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .map(AccountId::from))
    }

    async fn forget_person(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_PERSON)
            .bind(account.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_LANGUAGE)
            .bind(account.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn remember_language(
        &self,
        transaction: &mut Transaction,
        spoken: &SpokenLanguage,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_LANGUAGE)
            .bind(spoken.account.to_string())
            .bind(i64::try_from(spoken.version.count()).map_err(CatalogError::backend)?)
            .bind(spoken.language.tag())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn language_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<Language>, CatalogError> {
        sqlx::query_scalar::<_, String>(LANGUAGE_OF)
            .bind(account.to_string())
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .map(|tag| {
                Language::told(&tag)
                    .ok_or_else(|| kept::unreadable(format!("{tag:?} is no language")))
            })
            .transpose()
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

    async fn remember_project_name(
        &self,
        transaction: &mut Transaction,
        named: &ProjectName,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_PROJECT_NAME)
            .bind(named.project.to_string())
            .bind(i64::try_from(named.version.count()).map_err(CatalogError::backend)?)
            .bind(&named.name)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn project_names(
        &self,
        projects: &[ProjectLink],
    ) -> Result<Vec<ProjectName>, CatalogError> {
        sqlx::query(PROJECT_NAMES)
            .bind(Json(
                projects.iter().map(ToString::to_string).collect::<Vec<_>>(),
            ))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row: &SqliteRow| {
                let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;

                Ok(ProjectName {
                    project: ProjectLink::from(
                        row.try_get::<String, _>("project")
                            .map_err(CatalogError::backend)?
                            .as_str(),
                    ),
                    version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
                    name: row.try_get("name").map_err(CatalogError::backend)?,
                })
            })
            .collect()
    }

    async fn lay_project_tombstone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_PROJECT_TOMBSTONE)
            .bind(project.to_string())
            .bind(text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_PROJECT_NAME)
            .bind(project.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn has_project_tombstone(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError> {
        sqlx::query_scalar(HAS_PROJECT_TOMBSTONE)
            .bind(project.to_string())
            .fetch_one(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)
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
            .bind(text::to_text(dismissed_before))
            .bind(text::to_text(noted_before))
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

    async fn forget(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_NOTICE_TOMBSTONE)
            .bind(notice.to_string())
            .bind(text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(notice.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_notice_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_NOTICE_TOMBSTONES)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn forget_project_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_PROJECT_TOMBSTONES)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}

fn to_person(row: &SqliteRow) -> Result<Person, CatalogError> {
    Ok(Person {
        account: AccountId::from(
            row.try_get::<String, _>("account")
                .map_err(CatalogError::backend)?,
        ),
        name: row.try_get("name").map_err(CatalogError::backend)?,
        email: EmailAddress::new(
            &row.try_get::<String, _>("email")
                .map_err(CatalogError::backend)?,
        )
        .map_err(CatalogError::backend)?,
    })
}
