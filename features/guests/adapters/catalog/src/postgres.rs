use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use guests_core::{
    AccountNameCatalog, CatalogError, GuestInvitationCatalog, GuestInvitationId,
    GuestInvitationSummary, KnownSubject, LinkToken, ProjectLink, Subject, SubjectCatalog,
};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::postgres::connection;

use crate::kept;
use crate::kept::{unreachable, unreadable};

const REMEMBER: &str = "
    INSERT INTO guest_invitations (
        invitation, version, subject_kind, subject_id, project, issued_by, purpose, token, joined,
        at_most, asks_password, issued_at, withdrawn_at, deleted_at, email, meant, known,
        address_told, account
    )
    SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19
    WHERE NOT EXISTS (SELECT 1 FROM guest_invitation_tombstones WHERE invitation = $1)
    ON CONFLICT (invitation) DO UPDATE
    SET version       = EXCLUDED.version,
        purpose       = EXCLUDED.purpose,
        joined        = EXCLUDED.joined,
        at_most       = EXCLUDED.at_most,
        asks_password = EXCLUDED.asks_password,
        withdrawn_at  = EXCLUDED.withdrawn_at,
        deleted_at    = EXCLUDED.deleted_at
    WHERE guest_invitations.version < EXCLUDED.version
";

const INVITATIONS_ON: &str = "
    SELECT invitation, version, subject_kind, subject_id, project, issued_by, purpose, token, joined,
           at_most, asks_password, issued_at, withdrawn_at, deleted_at, email, meant, known,
           address_told, account
    FROM guest_invitations
    WHERE subject_kind = $1 AND subject_id = $2 AND deleted_at IS NULL
    ORDER BY withdrawn_at IS NOT NULL, issued_at DESC, invitation DESC
";

const WITH_TOKEN: &str = "
    SELECT invitation, version, subject_kind, subject_id, project, issued_by, purpose, token, joined,
           at_most, asks_password, issued_at, withdrawn_at, deleted_at, email, meant, known,
           address_told, account
    FROM guest_invitations
    WHERE token = $1
";

const STANDING_ISSUED_BY: &str = "
    SELECT invitation FROM guest_invitations
    WHERE project = $1 AND issued_by = $2 AND withdrawn_at IS NULL AND deleted_at IS NULL
    ORDER BY invitation
";

const WITHDRAWN_BEFORE: &str = "
    SELECT invitation FROM guest_invitations
    WHERE deleted_at IS NULL AND withdrawn_at < $1
    ORDER BY invitation
    LIMIT $2
";

const DELETED_BEFORE: &str = "
    SELECT invitation FROM guest_invitations
    WHERE deleted_at < $1
    ORDER BY invitation
    LIMIT $2
";

const FORGET_INVITATION: &str = "DELETE FROM guest_invitations WHERE invitation = $1";

const LAY_INVITATION_TOMBSTONE: &str = "
    INSERT INTO guest_invitation_tombstones (invitation, laid_at) VALUES ($1, $2)
    ON CONFLICT DO NOTHING
";

const FORGET_OLD_INVITATION_TOMBSTONES: &str = "
    DELETE FROM guest_invitation_tombstones WHERE invitation IN (
        SELECT invitation FROM guest_invitation_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, invitation
        LIMIT $2
    )
";

const KEEP_SUBJECT: &str = "
    INSERT INTO subjects (subject_kind, subject_id, project, open_until, version)
    SELECT $1, $2, $3, $4, $5
    WHERE NOT EXISTS (
        SELECT 1 FROM subject_tombstones WHERE subject_kind = $1 AND subject_id = $2
    )
    ON CONFLICT (subject_kind, subject_id) DO UPDATE
    SET project    = EXCLUDED.project,
        open_until = EXCLUDED.open_until,
        version    = EXCLUDED.version
    WHERE subjects.version < EXCLUDED.version
";

const FORGET_SUBJECT: &str = "DELETE FROM subjects WHERE subject_kind = $1 AND subject_id = $2";

const LAY_SUBJECT_TOMBSTONE: &str = "
    INSERT INTO subject_tombstones (subject_kind, subject_id, laid_at) VALUES ($1, $2, $3)
    ON CONFLICT DO NOTHING
";

const FORGET_SUBJECT_NAME: &str =
    "DELETE FROM subject_names WHERE subject_kind = $1 AND subject_id = $2";

const KEEP_SUBJECT_NAME: &str = "
    INSERT INTO subject_names (subject_kind, subject_id, name, version)
    SELECT $1, $2, $3, $4
    WHERE NOT EXISTS (
        SELECT 1 FROM subject_tombstones WHERE subject_kind = $1 AND subject_id = $2
    )
    ON CONFLICT (subject_kind, subject_id) DO UPDATE
    SET name    = EXCLUDED.name,
        version = EXCLUDED.version
    WHERE subject_names.version < EXCLUDED.version
";

const SUBJECT_NAME: &str =
    "SELECT name FROM subject_names WHERE subject_kind = $1 AND subject_id = $2";

const REMEMBER_ACCOUNT_NAME: &str = "
    INSERT INTO account_names (account, name)
    SELECT $1, $2
    WHERE NOT EXISTS (SELECT 1 FROM account_name_tombstones WHERE account = $1)
    ON CONFLICT (account) DO UPDATE SET name = EXCLUDED.name
";

const FORGET_ACCOUNT_NAME: &str = "DELETE FROM account_names WHERE account = $1";

const LAY_ACCOUNT_NAME_TOMBSTONE: &str = "
    INSERT INTO account_name_tombstones (account, laid_at) VALUES ($1, $2)
    ON CONFLICT DO NOTHING
";

const FORGET_OLD_ACCOUNT_NAME_TOMBSTONES: &str = "
    DELETE FROM account_name_tombstones WHERE account IN (
        SELECT account FROM account_name_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, account
        LIMIT $2
    )
";

const ACCOUNT_NAME: &str = "SELECT name FROM account_names WHERE account = $1";

const KNOWN_SUBJECT: &str =
    "SELECT project, open_until FROM subjects WHERE subject_kind = $1 AND subject_id = $2";

const CLOSED_BEFORE: &str = "
    SELECT subject_kind, subject_id FROM subjects
    WHERE open_until < $1
    ORDER BY subject_kind, subject_id
";

const FORGET_OLD_SUBJECT_TOMBSTONES: &str = "
    DELETE FROM subject_tombstones WHERE (subject_kind, subject_id) IN (
        SELECT subject_kind, subject_id FROM subject_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, subject_kind, subject_id
        LIMIT $2
    )
";

const LEDGER: &str = "_sqlx_migrations_guests";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// The invitations to each subject, on PostgreSQL.
pub struct PostgresGuestInvitationCatalog {
    pool: PgPool,
}

/// The subjects heard of, on PostgreSQL, with a tombstone for each one gone.
pub struct PostgresSubjectCatalog {
    pool: PgPool,
}

/// The names accounts signed up with, on PostgreSQL, with a tombstone for each account deleted.
pub struct PostgresAccountNameCatalog {
    pool: PgPool,
}

impl PostgresAccountNameCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl PostgresGuestInvitationCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl PostgresSubjectCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn summary_of(row: &PgRow) -> Result<GuestInvitationSummary, CatalogError> {
    let id: String = row.try_get("invitation").map_err(unreachable)?;
    let version: i64 = row.try_get("version").map_err(unreachable)?;
    let kind: String = row.try_get("subject_kind").map_err(unreachable)?;
    let subject: String = row.try_get("subject_id").map_err(unreachable)?;
    let project: String = row.try_get("project").map_err(unreachable)?;
    let issued_by: Option<String> = row.try_get("issued_by").map_err(unreachable)?;

    Ok(GuestInvitationSummary {
        id: id
            .parse::<GuestInvitationId>()
            .map_err(|_| unreadable(format!("{id:?} is no invitation")))?,
        version: Version::of(u64::try_from(version).map_err(unreachable)?),
        subject: kept::subject_read(&kind, &subject)?,
        project: ProjectLink::from(project.as_str()),
        issued_by: issued_by.map(AccountId::from),
        meant: kept::meant_read(
            row.try_get::<String, _>("meant")
                .map_err(unreachable)?
                .as_str(),
            row.try_get("purpose").map_err(unreachable)?,
            row.try_get("email").map_err(unreachable)?,
            row.try_get("at_most").map_err(unreachable)?,
            row.try_get("account").map_err(unreachable)?,
        )?,
        token: LinkToken::kept(row.try_get("token").map_err(unreachable)?),
        joined: kept::counted(row.try_get("joined").map_err(unreachable)?)?,
        asks_password: row.try_get("asks_password").map_err(unreachable)?,
        issued_at: row.try_get("issued_at").map_err(unreachable)?,
        withdrawn_at: row.try_get("withdrawn_at").map_err(unreachable)?,
        deleted_at: row.try_get("deleted_at").map_err(unreachable)?,
        known: kept::known_read(
            row.try_get("known").map_err(unreachable)?,
            row.try_get("address_told").map_err(unreachable)?,
        )?,
    })
}

fn invitations_of(ids: Vec<String>) -> Result<Vec<GuestInvitationId>, CatalogError> {
    ids.into_iter()
        .map(|id| {
            id.parse::<GuestInvitationId>()
                .map_err(|_| unreadable(format!("{id:?} is no invitation")))
        })
        .collect()
}

#[async_trait]
impl GuestInvitationCatalog for PostgresGuestInvitationCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestInvitationSummary,
    ) -> Result<(), CatalogError> {
        let (kind, subject) = kept::subject_columns(&summary.subject);
        let meant = kept::meant_columns(&summary.meant)?;
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(unreachable)?)
            .bind(kind)
            .bind(subject)
            .bind(summary.project.as_str())
            .bind(summary.issued_by.as_ref().map(AccountId::as_str))
            .bind(meant.purpose)
            .bind(summary.token.as_str())
            .bind(kept::stored(summary.joined)?)
            .bind(meant.at_most)
            .bind(summary.asks_password)
            .bind(summary.issued_at)
            .bind(summary.withdrawn_at)
            .bind(summary.deleted_at)
            .bind(meant.email)
            .bind(meant.meant)
            .bind(
                summary
                    .known
                    .as_ref()
                    .map(|invited| invited.known.to_string()),
            )
            .bind(summary.known.as_ref().map(|invited| invited.address_told))
            .bind(meant.account)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn invitations_on(
        &self,
        subject: &Subject,
    ) -> Result<Vec<GuestInvitationSummary>, CatalogError> {
        let (kind, id) = kept::subject_columns(subject);

        sqlx::query(INVITATIONS_ON)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(summary_of)
            .collect()
    }

    async fn with_token(
        &self,
        token: &LinkToken,
    ) -> Result<Option<GuestInvitationSummary>, CatalogError> {
        sqlx::query(WITH_TOKEN)
            .bind(token.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?
            .as_ref()
            .map(summary_of)
            .transpose()
    }

    async fn standing_issued_by(
        &self,
        account: &AccountId,
        project: &ProjectLink,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        invitations_of(
            sqlx::query_scalar::<_, String>(STANDING_ISSUED_BY)
                .bind(project.as_str())
                .bind(account.as_str())
                .fetch_all(&self.pool)
                .await
                .map_err(unreachable)?,
        )
    }

    async fn withdrawn_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        invitations_of(
            sqlx::query_scalar::<_, String>(WITHDRAWN_BEFORE)
                .bind(before)
                .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
                .fetch_all(&self.pool)
                .await
                .map_err(unreachable)?,
        )
    }

    async fn deleted_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        invitations_of(
            sqlx::query_scalar::<_, String>(DELETED_BEFORE)
                .bind(before)
                .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
                .fetch_all(&self.pool)
                .await
                .map_err(unreachable)?,
        )
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &GuestInvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let connection = connection(transaction).map_err(unreachable)?;
        sqlx::query(FORGET_INVITATION)
            .bind(id.to_string())
            .execute(&mut *connection)
            .await
            .map_err(unreachable)?;
        sqlx::query(LAY_INVITATION_TOMBSTONE)
            .bind(id.to_string())
            .bind(at)
            .execute(&mut *connection)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_INVITATION_TOMBSTONES)
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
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
        let (kind, id) = kept::subject_columns(subject);
        sqlx::query(KEEP_SUBJECT)
            .bind(kind)
            .bind(id)
            .bind(known.project.as_str())
            .bind(known.open_until)
            .bind(i64::try_from(version).map_err(unreachable)?)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let (kind, id) = kept::subject_columns(subject);
        let connection = connection(transaction).map_err(unreachable)?;
        for forgetting in [FORGET_SUBJECT, FORGET_SUBJECT_NAME] {
            sqlx::query(forgetting)
                .bind(kind)
                .bind(id)
                .execute(&mut *connection)
                .await
                .map_err(unreachable)?;
        }
        sqlx::query(LAY_SUBJECT_TOMBSTONE)
            .bind(kind)
            .bind(id)
            .bind(at)
            .execute(&mut *connection)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn known(&self, subject: &Subject) -> Result<Option<KnownSubject>, CatalogError> {
        let (kind, id) = kept::subject_columns(subject);

        sqlx::query(KNOWN_SUBJECT)
            .bind(kind)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?
            .map(|row| {
                let project: String = row.try_get("project").map_err(unreachable)?;

                Ok(KnownSubject {
                    project: ProjectLink::from(project.as_str()),
                    open_until: row.try_get("open_until").map_err(unreachable)?,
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
        let (kind, id) = kept::subject_columns(subject);
        sqlx::query(KEEP_SUBJECT_NAME)
            .bind(kind)
            .bind(id)
            .bind(name)
            .bind(i64::try_from(version).map_err(unreachable)?)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn name_of(&self, subject: &Subject) -> Result<Option<String>, CatalogError> {
        let (kind, id) = kept::subject_columns(subject);

        sqlx::query_scalar::<_, String>(SUBJECT_NAME)
            .bind(kind)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)
    }

    async fn closed_before(&self, before: OffsetDateTime) -> Result<Vec<Subject>, CatalogError> {
        sqlx::query(CLOSED_BEFORE)
            .bind(before)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(|row| {
                let kind: String = row.try_get("subject_kind").map_err(unreachable)?;
                let id: String = row.try_get("subject_id").map_err(unreachable)?;

                kept::subject_read(&kind, &id)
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
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }
}

#[async_trait]
impl AccountNameCatalog for PostgresAccountNameCatalog {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_ACCOUNT_NAME)
            .bind(account.as_str())
            .bind(name)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let connection = connection(transaction).map_err(unreachable)?;
        sqlx::query(FORGET_ACCOUNT_NAME)
            .bind(account.as_str())
            .execute(&mut *connection)
            .await
            .map_err(unreachable)?;
        sqlx::query(LAY_ACCOUNT_NAME_TOMBSTONE)
            .bind(account.as_str())
            .bind(at)
            .execute(&mut *connection)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_ACCOUNT_NAME_TOMBSTONES)
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }

    async fn name_of(&self, account: &AccountId) -> Result<Option<String>, CatalogError> {
        sqlx::query_scalar::<_, String>(ACCOUNT_NAME)
            .bind(account.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)
    }
}
