use async_trait::async_trait;
use clock::text;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use notifications_core::{
    AddressDigest, AddressKey, AddressKeys, CatalogError, Channel, NoticeCatalog, NoticeId,
    NoticeSummary, Person, ProjectLink, ProjectName, SpokenLanguage, Subject,
};
use speech::Language;
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::types::Json;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite::connection;

use crate::kept;
use crate::kept::{KeptAbout, KeptChannel};
use crate::kept::{unreachable, unreadable};

const REMEMBER: &str = "
    INSERT INTO notices (
        notice, version, account, project, subject_kind, subject_id, about, channels, noted_at,
        dismissed_at
    )
    SELECT ?1, ?2, ?3, ?4, ?8, ?9, ?5, ?10, ?6, ?7
    WHERE NOT EXISTS (SELECT 1 FROM notice_tombstones WHERE notice = ?1)
    ON CONFLICT (notice) DO UPDATE
    SET version   = excluded.version,
        account   = excluded.account,
        project   = excluded.project,
        subject_kind = excluded.subject_kind,
        subject_id   = excluded.subject_id,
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

fn summary_of(row: &SqliteRow) -> Result<NoticeSummary, CatalogError> {
    let id: String = row.try_get("notice").map_err(unreachable)?;
    let version: i64 = row.try_get("version").map_err(unreachable)?;
    let noted_at: String = row.try_get("noted_at").map_err(unreachable)?;

    Ok(NoticeSummary {
        id: id
            .parse::<NoticeId>()
            .map_err(|_| unreadable(format!("{id:?} is no notice")))?,
        version: Version::of(u64::try_from(version).map_err(unreachable)?),
        account: row
            .try_get::<Option<String>, _>("account")
            .map_err(unreachable)?
            .map(AccountId::from),
        about: kept::read(
            row.try_get("project").map_err(unreachable)?,
            (
                row.try_get("subject_kind").map_err(unreachable)?,
                row.try_get("subject_id").map_err(unreachable)?,
            ),
            row.try_get::<Json<KeptAbout>, _>("about")
                .map_err(unreachable)?
                .0,
        )?,
        channels: kept::read_channels(
            row.try_get::<Json<Vec<KeptChannel>>, _>("channels")
                .map_err(unreachable)?
                .0,
        ),
        noted_at: text::read(&noted_at)
            .ok_or_else(|| unreadable(format!("{noted_at:?} is no moment")))?,
        dismissed_at: row
            .try_get::<Option<String>, _>("dismissed_at")
            .map_err(unreachable)?
            .map(|written| {
                text::read(&written).ok_or_else(|| unreadable(format!("{written:?} is no moment")))
            })
            .transpose()?,
    })
}

const REMEMBER_RESUBSCRIBED: &str = "
    INSERT INTO resubscribed_addresses (address, resubscribed_at) VALUES (?1, ?2)
    ON CONFLICT (address) DO NOTHING
";

const FORGET_RESUBSCRIBED: &str = "DELETE FROM resubscribed_addresses WHERE address = ?1";

const RESUBSCRIBED_BEFORE: &str = "
    SELECT address FROM resubscribed_addresses
    WHERE resubscribed_at < ?1
    ORDER BY resubscribed_at, address
    LIMIT ?2
";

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
            .bind(i64::try_from(summary.version.count()).map_err(unreachable)?)
            .bind(summary.account.as_ref().map(ToString::to_string))
            .bind(kept::project_of(&summary.about))
            .bind(Json(kept::kept_as(&summary.about)))
            .bind(text::written(summary.noted_at))
            .bind(summary.dismissed_at.map(text::written))
            .bind(subject.0)
            .bind(subject.1)
            .bind(Json(kept::kept_channels(&summary.channels)))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn open_for(
        &self,
        account: &AccountId,
        channel: Channel,
    ) -> Result<Vec<NoticeSummary>, CatalogError> {
        sqlx::query(OPEN_FOR)
            .bind(account.to_string())
            .bind(kept::channel_named(channel))
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(summary_of)
            .collect()
    }

    async fn remember_person(
        &self,
        transaction: &mut Transaction,
        person: &Person,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_OTHERS_AT_ADDRESS)
            .bind(person.email.as_str())
            .bind(person.account.to_string())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        sqlx::query(REMEMBER_PERSON)
            .bind(person.account.to_string())
            .bind(&person.name)
            .bind(person.email.as_str())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn people(&self, accounts: &[AccountId]) -> Result<Vec<Person>, CatalogError> {
        sqlx::query(PEOPLE)
            .bind(Json(
                accounts.iter().map(ToString::to_string).collect::<Vec<_>>(),
            ))
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(|row: &SqliteRow| {
                Ok(Person {
                    account: AccountId::from(
                        row.try_get::<String, _>("account").map_err(unreachable)?,
                    ),
                    name: row.try_get("name").map_err(unreachable)?,
                    email: EmailAddress::new(
                        &row.try_get::<String, _>("email").map_err(unreachable)?,
                    )
                    .map_err(unreachable)?,
                })
            })
            .collect()
    }

    async fn account_at(&self, email: &EmailAddress) -> Result<Option<AccountId>, CatalogError> {
        Ok(sqlx::query_scalar::<_, String>(ACCOUNT_AT)
            .bind(email.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?
            .map(AccountId::from))
    }

    async fn forget_person(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_PERSON)
            .bind(account.to_string())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        sqlx::query(FORGET_LANGUAGE)
            .bind(account.to_string())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn remember_language(
        &self,
        transaction: &mut Transaction,
        spoken: &SpokenLanguage,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_LANGUAGE)
            .bind(spoken.account.to_string())
            .bind(i64::try_from(spoken.version.count()).map_err(unreachable)?)
            .bind(spoken.language.tag())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn language_of(&self, account: &AccountId) -> Result<Option<Language>, CatalogError> {
        sqlx::query_scalar::<_, String>(LANGUAGE_OF)
            .bind(account.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?
            .map(|tag| {
                Language::told(&tag).ok_or_else(|| unreadable(format!("{tag:?} is no language")))
            })
            .transpose()
    }

    async fn notices_of(&self, account: &AccountId) -> Result<Vec<NoticeId>, CatalogError> {
        sqlx::query_scalar::<_, String>(NOTICES_OF)
            .bind(account.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .into_iter()
            .map(|id| {
                id.parse::<NoticeId>()
                    .map_err(|_| unreadable(format!("{id:?} is no notice")))
            })
            .collect()
    }

    async fn notices_about(&self, subject: &Subject) -> Result<Vec<NoticeId>, CatalogError> {
        let (kind, id) = kept::subject_columns(subject);
        sqlx::query_scalar::<_, String>(NOTICES_ABOUT)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .into_iter()
            .map(|id| {
                id.parse::<NoticeId>()
                    .map_err(|_| unreadable(format!("{id:?} is no notice")))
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
            .bind(i64::try_from(named.version.count()).map_err(unreachable)?)
            .bind(&named.name)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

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
            .map_err(unreachable)?
            .iter()
            .map(|row: &SqliteRow| {
                let version: i64 = row.try_get("version").map_err(unreachable)?;

                Ok(ProjectName {
                    project: ProjectLink::from(
                        row.try_get::<String, _>("project")
                            .map_err(unreachable)?
                            .as_str(),
                    ),
                    version: Version::of(u64::try_from(version).map_err(unreachable)?),
                    name: row.try_get("name").map_err(unreachable)?,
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
            .bind(text::written(at))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        sqlx::query(FORGET_PROJECT_NAME)
            .bind(project.to_string())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn has_project_tombstone(&self, project: &ProjectLink) -> Result<bool, CatalogError> {
        sqlx::query_scalar(HAS_PROJECT_TOMBSTONE)
            .bind(project.to_string())
            .fetch_one(&self.pool)
            .await
            .map_err(unreachable)
    }

    async fn accounts_noticed_about(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<AccountId>, CatalogError> {
        Ok(sqlx::query_scalar::<_, String>(ACCOUNTS_NOTICED_ABOUT)
            .bind(project.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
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
            .bind(text::written(dismissed_before))
            .bind(text::written(noted_before))
            .bind(i64::try_from(at_most).map_err(unreachable)?)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .into_iter()
            .map(|id| {
                id.parse::<NoticeId>()
                    .map_err(|_| unreadable(format!("{id:?} is no notice")))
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
            .bind(text::written(at))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        sqlx::query(FORGET)
            .bind(notice.to_string())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_notice_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_NOTICE_TOMBSTONES)
            .bind(text::written(before))
            .bind(i64::try_from(at_most).map_err(unreachable)?)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }

    async fn forget_project_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_PROJECT_TOMBSTONES)
            .bind(text::written(before))
            .bind(i64::try_from(at_most).map_err(unreachable)?)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }

    async fn remember_resubscribed(
        &self,
        transaction: &mut Transaction,
        address: &AddressDigest,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_RESUBSCRIBED)
            .bind(address.as_str())
            .bind(text::written(at))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_resubscribed(
        &self,
        transaction: &mut Transaction,
        address: &AddressDigest,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_RESUBSCRIBED)
            .bind(address.as_str())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn resubscribed_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<AddressDigest>, CatalogError> {
        let due: Vec<String> = sqlx::query_scalar(RESUBSCRIBED_BEFORE)
            .bind(text::written(before))
            .bind(i64::try_from(at_most).map_err(unreachable)?)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?;

        Ok(due.into_iter().map(AddressDigest::kept).collect())
    }
}

const DRAW_KEY: &str =
    "INSERT INTO address_key (only_one, key) VALUES (1, ?1) ON CONFLICT (only_one) DO NOTHING";

const KEPT_KEY: &str = "SELECT key FROM address_key";

pub struct SqliteAddressKeys {
    pool: SqlitePool,
}

impl SqliteAddressKeys {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AddressKeys for SqliteAddressKeys {
    async fn key(&self) -> Result<AddressKey, CatalogError> {
        let kept: Option<Vec<u8>> = sqlx::query_scalar(KEPT_KEY)
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?;
        let kept = match kept {
            Some(kept) => kept,
            None => {
                sqlx::query(DRAW_KEY)
                    .bind(AddressKey::drawn().as_bytes())
                    .execute(&self.pool)
                    .await
                    .map_err(unreachable)?;
                sqlx::query_scalar(KEPT_KEY)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(unreachable)?
            }
        };

        AddressKey::kept(&kept)
            .ok_or_else(|| CatalogError::Backend("the address key kept is not 32 bytes".into()))
    }
}
