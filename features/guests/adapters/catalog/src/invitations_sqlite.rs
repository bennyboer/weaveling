use async_trait::async_trait;
use clock::text;
use eventsourcing::{AccountId, Version};
use guests_core::{
    CatalogError, GuestInvitationCatalog, GuestInvitationId, GuestInvitationSummary, LinkToken,
    ProjectLink, Subject,
};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::kept;

const REMEMBER: &str = "
    INSERT INTO guest_invitations (
        invitation, version, subject_kind, subject_id, project, issued_by, purpose, token, joined,
        at_most, asks_password, issued_at, withdrawn_at, deleted_at, email, meant, known,
        address_told, account, issuer_membership_version
    )
    SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19,
           ?20
    WHERE NOT EXISTS (SELECT 1 FROM guest_invitation_tombstones WHERE invitation = ?1)
    ON CONFLICT (invitation) DO UPDATE
    SET version       = excluded.version,
        purpose       = excluded.purpose,
        joined        = excluded.joined,
        at_most       = excluded.at_most,
        asks_password = excluded.asks_password,
        withdrawn_at  = excluded.withdrawn_at,
        deleted_at    = excluded.deleted_at
    WHERE guest_invitations.version < excluded.version
";

const INVITATIONS_ON: &str = "
    SELECT invitation, version, subject_kind, subject_id, project, issued_by, purpose, token, joined,
           at_most, asks_password, issued_at, withdrawn_at, deleted_at, email, meant, known,
           address_told, account, issuer_membership_version
    FROM guest_invitations
    WHERE subject_kind = ?1 AND subject_id = ?2 AND deleted_at IS NULL
    ORDER BY withdrawn_at IS NOT NULL, issued_at DESC, invitation DESC
";

const WITH_TOKEN: &str = "
    SELECT invitation, version, subject_kind, subject_id, project, issued_by, purpose, token, joined,
           at_most, asks_password, issued_at, withdrawn_at, deleted_at, email, meant, known,
           address_told, account, issuer_membership_version
    FROM guest_invitations
    WHERE token = ?1
";

const STANDING_ISSUED_BEFORE_LEAVING: &str = "
    SELECT invitation FROM guest_invitations
    WHERE project = ?1 AND issued_by = ?2 AND withdrawn_at IS NULL AND deleted_at IS NULL
      AND (issuer_membership_version IS NULL OR issuer_membership_version < ?3)
    ORDER BY invitation
";

const REMEMBER_MEMBER_GONE: &str = "
    INSERT INTO members_gone (project, account, leaving_version, laid_at)
    VALUES (?1, ?2, ?3, ?4)
    ON CONFLICT (project, account) DO UPDATE
    SET leaving_version = excluded.leaving_version,
        laid_at         = excluded.laid_at
    WHERE members_gone.leaving_version < excluded.leaving_version
";

const LEAVING_VERSION_OF: &str = "
    SELECT leaving_version FROM members_gone WHERE project = ?1 AND account = ?2
";

const FORGET_OLD_MEMBERS_GONE: &str = "
    DELETE FROM members_gone WHERE (project, account) IN (
        SELECT project, account FROM members_gone
        WHERE laid_at < ?1
        ORDER BY laid_at, project, account
        LIMIT ?2
    )
";

const WITHDRAWN_BEFORE: &str = "
    SELECT invitation FROM guest_invitations
    WHERE deleted_at IS NULL AND withdrawn_at < ?1
    ORDER BY invitation
    LIMIT ?2
";

const DELETED_BEFORE: &str = "
    SELECT invitation FROM guest_invitations
    WHERE deleted_at < ?1
    ORDER BY invitation
    LIMIT ?2
";

const FORGET_INVITATION: &str = "DELETE FROM guest_invitations WHERE invitation = ?1";

const LAY_INVITATION_TOMBSTONE: &str = "
    INSERT INTO guest_invitation_tombstones (invitation, laid_at) VALUES (?1, ?2)
    ON CONFLICT DO NOTHING
";

const FORGET_OLD_INVITATION_TOMBSTONES: &str = "
    DELETE FROM guest_invitation_tombstones WHERE invitation IN (
        SELECT invitation FROM guest_invitation_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, invitation
        LIMIT ?2
    )
";

/// The invitations to each subject, on SQLite.
pub struct SqliteGuestInvitationCatalog {
    pool: SqlitePool,
}

impl SqliteGuestInvitationCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn to_summary(row: &SqliteRow) -> Result<GuestInvitationSummary, CatalogError> {
    let id: String = row.try_get("invitation").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let kind: String = row.try_get("subject_kind").map_err(CatalogError::backend)?;
    let subject: String = row.try_get("subject_id").map_err(CatalogError::backend)?;
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let issued_by: Option<String> = row.try_get("issued_by").map_err(CatalogError::backend)?;

    Ok(GuestInvitationSummary {
        id: id
            .parse::<GuestInvitationId>()
            .map_err(|_| kept::unreadable(format!("{id:?} is no invitation")))?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        subject: kept::subjects::to_subject(&kind, &subject)?,
        project: ProjectLink::from(project.as_str()),
        issued_by: issued_by.map(AccountId::from),
        issuer_membership_version: row
            .try_get::<Option<i64>, _>("issuer_membership_version")
            .map_err(CatalogError::backend)?
            .map(u64::try_from)
            .transpose()
            .map_err(CatalogError::backend)?
            .map(Version::of),
        meant: kept::guest_invitations::to_meant(
            row.try_get::<String, _>("meant")
                .map_err(CatalogError::backend)?
                .as_str(),
            row.try_get("purpose").map_err(CatalogError::backend)?,
            row.try_get("email").map_err(CatalogError::backend)?,
            row.try_get("at_most").map_err(CatalogError::backend)?,
            row.try_get("account").map_err(CatalogError::backend)?,
        )?,
        token: LinkToken::kept(row.try_get("token").map_err(CatalogError::backend)?),
        joined: kept::guest_invitations::to_count(
            row.try_get("joined").map_err(CatalogError::backend)?,
        )?,
        asks_password: row
            .try_get("asks_password")
            .map_err(CatalogError::backend)?,
        issued_at: crate::sqlite::to_moment(
            row.try_get("issued_at").map_err(CatalogError::backend)?,
        )?,
        withdrawn_at: crate::sqlite::to_optional_moment(
            row.try_get("withdrawn_at").map_err(CatalogError::backend)?,
        )?,
        deleted_at: crate::sqlite::to_optional_moment(
            row.try_get("deleted_at").map_err(CatalogError::backend)?,
        )?,
        known: kept::guest_invitations::to_invited_known_guest(
            row.try_get("known").map_err(CatalogError::backend)?,
            row.try_get("address_told").map_err(CatalogError::backend)?,
        )?,
    })
}

fn to_invitation_ids(ids: Vec<String>) -> Result<Vec<GuestInvitationId>, CatalogError> {
    ids.into_iter()
        .map(|id| {
            id.parse::<GuestInvitationId>()
                .map_err(|_| kept::unreadable(format!("{id:?} is no invitation")))
        })
        .collect()
}

#[async_trait]
impl GuestInvitationCatalog for SqliteGuestInvitationCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestInvitationSummary,
    ) -> Result<(), CatalogError> {
        let (kind, subject) = kept::subjects::to_subject_columns(&summary.subject);
        let meant = kept::guest_invitations::to_meant_columns(&summary.meant)?;
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(CatalogError::backend)?)
            .bind(kind)
            .bind(subject)
            .bind(summary.project.as_str())
            .bind(summary.issued_by.as_ref().map(AccountId::as_str))
            .bind(meant.purpose)
            .bind(summary.token.as_str())
            .bind(kept::guest_invitations::to_stored_count(summary.joined)?)
            .bind(meant.at_most)
            .bind(summary.asks_password)
            .bind(text::to_text(summary.issued_at))
            .bind(summary.withdrawn_at.map(text::to_text))
            .bind(summary.deleted_at.map(text::to_text))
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
            .bind(
                summary
                    .issuer_membership_version
                    .map(|version| i64::try_from(version.count()))
                    .transpose()
                    .map_err(CatalogError::backend)?,
            )
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn invitations_on(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
    ) -> Result<Vec<GuestInvitationSummary>, CatalogError> {
        let (kind, id) = kept::subjects::to_subject_columns(subject);

        sqlx::query(INVITATIONS_ON)
            .bind(kind)
            .bind(id)
            .fetch_all(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_summary)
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
            .map_err(CatalogError::backend)?
            .as_ref()
            .map(to_summary)
            .transpose()
    }

    async fn standing_issued_before_leaving(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: Version,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        to_invitation_ids(
            sqlx::query_scalar::<_, String>(STANDING_ISSUED_BEFORE_LEAVING)
                .bind(project.as_str())
                .bind(account.as_str())
                .bind(i64::try_from(leaving_version.count()).map_err(CatalogError::backend)?)
                .fetch_all(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?,
        )
    }

    async fn remember_member_gone(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_MEMBER_GONE)
            .bind(project.as_str())
            .bind(account.as_str())
            .bind(i64::try_from(leaving_version.count()).map_err(CatalogError::backend)?)
            .bind(text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn leaving_version_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        project: &ProjectLink,
    ) -> Result<Option<Version>, CatalogError> {
        sqlx::query_scalar::<_, i64>(LEAVING_VERSION_OF)
            .bind(project.as_str())
            .bind(account.as_str())
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .map(|version| u64::try_from(version).map(Version::of))
            .transpose()
            .map_err(CatalogError::backend)
    }

    async fn forget_members_gone_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_MEMBERS_GONE)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn withdrawn_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        to_invitation_ids(
            sqlx::query_scalar::<_, String>(WITHDRAWN_BEFORE)
                .bind(text::to_text(before))
                .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
                .fetch_all(&self.pool)
                .await
                .map_err(CatalogError::backend)?,
        )
    }

    async fn deleted_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError> {
        to_invitation_ids(
            sqlx::query_scalar::<_, String>(DELETED_BEFORE)
                .bind(text::to_text(before))
                .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
                .fetch_all(&self.pool)
                .await
                .map_err(CatalogError::backend)?,
        )
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &GuestInvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let connection = sqlite::connection(transaction).map_err(CatalogError::backend)?;
        sqlx::query(FORGET_INVITATION)
            .bind(id.to_string())
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(LAY_INVITATION_TOMBSTONE)
            .bind(id.to_string())
            .bind(text::to_text(at))
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_INVITATION_TOMBSTONES)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}
