use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use invitations_core::{
    CatalogError, InvitationCatalog, InvitationId, InvitationSummary, InvitationTokenDigest,
    ProjectLink,
};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::Transaction;
use transactions::sqlite;

use crate::TOMBSTONE_KIND;
use crate::kept::{outcome, scope};

const REMEMBER: &str = "
    INSERT INTO invitation_summaries
        (invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account)
    SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'invitation' AND id = ?1)
    ON CONFLICT (invitation) DO UPDATE
    SET version      = excluded.version,
        email        = excluded.email,
        issued_at    = excluded.issued_at,
        until        = excluded.until,
        outcome      = excluded.outcome,
        declined_for = excluded.declined_for,
        retire_after = excluded.retire_after,
        project      = excluded.project,
        project_role = excluded.project_role
    WHERE invitation_summaries.version <= excluded.version
";

const LISTED_AFTER: &str = "
    SELECT invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account
    FROM invitation_summaries
    WHERE outcome IN ('open', 'declined')
      AND project IS NULL
      AND (?1 IS NULL OR invitation < ?1)
    ORDER BY invitation DESC
    LIMIT ?2
";

const IN_PROJECT_AFTER: &str = "
    SELECT invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account
    FROM invitation_summaries
    WHERE outcome IN ('open', 'declined')
      AND project = ?1
      AND (?2 IS NULL OR invitation < ?2)
    ORDER BY invitation DESC
    LIMIT ?3
";

const OPEN_TO: &str = "
    SELECT invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account
    FROM invitation_summaries
    WHERE email = ?1 AND outcome = 'open'
    ORDER BY invitation DESC
";

const OPEN_INTO: &str = "
    SELECT DISTINCT email
    FROM invitation_summaries
    WHERE project = ?1 AND outcome = 'open'
    ORDER BY email
";

const WITH_DIGEST: &str = "
    SELECT invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account
    FROM invitation_summaries
    WHERE digest = ?1
";

const DUE_FOR_RETIRING: &str = "
    SELECT invitation
    FROM invitation_summaries
    WHERE retire_after < ?1
    ORDER BY retire_after
    LIMIT ?2
";

const IDS_AFTER: &str = "SELECT invitation FROM invitation_summaries WHERE invitation > ?1 ORDER BY invitation LIMIT ?2";

const COUNT: &str = "SELECT count(*) FROM invitation_summaries";

const FORGET: &str = "DELETE FROM invitation_summaries WHERE invitation = ?1";

pub struct SqliteInvitationCatalog {
    pool: SqlitePool,
    tombstones: SqliteTombstones,
}

impl SqliteInvitationCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            tombstones: SqliteTombstones::new(pool.clone()),
            pool,
        }
    }
}

fn moment(row: &SqliteRow, column: &str) -> Result<OffsetDateTime, CatalogError> {
    let stored: i64 = row.try_get(column).map_err(CatalogError::backend)?;

    clock::from_microseconds(stored).ok_or_else(|| {
        CatalogError::Backend(format!("{column} holds {stored}, which is no time").into())
    })
}

fn to_summary(row: &SqliteRow) -> Result<InvitationSummary, CatalogError> {
    let invitation: String = row.try_get("invitation").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let email: String = row.try_get("email").map_err(CatalogError::backend)?;
    let kept: String = row.try_get("outcome").map_err(CatalogError::backend)?;
    let declined_for: Option<String> =
        row.try_get("declined_for").map_err(CatalogError::backend)?;
    let project: Option<String> = row.try_get("project").map_err(CatalogError::backend)?;
    let project_role: Option<String> =
        row.try_get("project_role").map_err(CatalogError::backend)?;
    let issued_by: Option<String> = row.try_get("issued_by").map_err(CatalogError::backend)?;
    let for_account: Option<String> = row.try_get("for_account").map_err(CatalogError::backend)?;
    let digest: String = row.try_get("digest").map_err(CatalogError::backend)?;

    Ok(InvitationSummary {
        id: invitation.parse().map_err(CatalogError::backend)?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        to: EmailAddress::new(&email).map_err(CatalogError::backend)?,
        digest: InvitationTokenDigest::kept(digest),
        scope: scope::read(project, project_role.as_deref())?,
        issued_by: issued_by.map(AccountId::from),
        issued_at: moment(row, "issued_at")?,
        until: moment(row, "until")?,
        outcome: outcome::read(&kept, declined_for.as_deref())?,
        retire_after: moment(row, "retire_after")?,
        for_account: for_account.map(AccountId::from),
    })
}

#[async_trait]
impl InvitationCatalog for SqliteInvitationCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &InvitationSummary,
    ) -> Result<(), CatalogError> {
        let (kept, declined_for) = outcome::to_columns(summary.outcome);
        let (project, project_role) = scope::to_columns(&summary.scope);

        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(CatalogError::backend)?)
            .bind(summary.to.as_str())
            .bind(clock::in_microseconds(summary.issued_at))
            .bind(clock::in_microseconds(summary.until))
            .bind(kept)
            .bind(declined_for)
            .bind(clock::in_microseconds(summary.retire_after))
            .bind(project)
            .bind(project_role)
            .bind(summary.issued_by.as_ref().map(AccountId::as_str))
            .bind(summary.digest.as_str())
            .bind(summary.for_account.as_ref().map(AccountId::as_str))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn listed_after(
        &self,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationSummary>, CatalogError> {
        let found = sqlx::query(LISTED_AFTER)
            .bind(after.map(ToString::to_string))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationSummary>, CatalogError> {
        let found = sqlx::query(IN_PROJECT_AFTER)
            .bind(project.as_str())
            .bind(after.map(ToString::to_string))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn open_to(&self, to: &EmailAddress) -> Result<Vec<InvitationSummary>, CatalogError> {
        let found = sqlx::query(OPEN_TO)
            .bind(to.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn open_into(&self, project: &ProjectLink) -> Result<Vec<EmailAddress>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(OPEN_INTO)
            .bind(project.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|email| EmailAddress::new(email).map_err(CatalogError::backend))
            .collect()
    }

    async fn with_digest(
        &self,
        digest: &InvitationTokenDigest,
    ) -> Result<Option<InvitationSummary>, CatalogError> {
        sqlx::query(WITH_DIGEST)
            .bind(digest.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .as_ref()
            .map(to_summary)
            .transpose()
    }

    async fn due_for_retiring(
        &self,
        now: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<InvitationId>, CatalogError> {
        let due: Vec<String> = sqlx::query_scalar(DUE_FOR_RETIRING)
            .bind(clock::in_microseconds(now))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        due.iter()
            .map(|invitation| invitation.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn ids_after(
        &self,
        after: Option<InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|invitation| invitation.parse().map_err(CatalogError::backend))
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
        invitation: &InvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, TOMBSTONE_KIND, &invitation.to_string(), at)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(invitation.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}
