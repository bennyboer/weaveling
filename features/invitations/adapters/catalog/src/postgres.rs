use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use invitations_core::{
    CatalogError, InvitationCatalog, InvitationId, InvitationSummary, InvitationTokenDigest,
    Person, ProjectLink, ProjectName, TokenKey, TokenKeys,
};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::postgres::connection;

use crate::{outcome, scope};

const REMEMBER: &str = "
    INSERT INTO invitation_summaries
        (invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account)
    SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13
    WHERE NOT EXISTS (SELECT 1 FROM invitation_tombstones WHERE invitation = $1)
    ON CONFLICT (invitation) DO UPDATE
    SET version      = EXCLUDED.version,
        email        = EXCLUDED.email,
        issued_at    = EXCLUDED.issued_at,
        until        = EXCLUDED.until,
        outcome      = EXCLUDED.outcome,
        declined_for = EXCLUDED.declined_for,
        retire_after = EXCLUDED.retire_after,
        project      = EXCLUDED.project,
        project_role = EXCLUDED.project_role
    WHERE invitation_summaries.version < EXCLUDED.version
";

const LISTED_AFTER: &str = "
    SELECT invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account
    FROM invitation_summaries
    WHERE outcome IN ('open', 'declined')
      AND project IS NULL
      AND ($1::TEXT IS NULL OR invitation < $1)
    ORDER BY invitation DESC
    LIMIT $2
";

const IN_PROJECT_AFTER: &str = "
    SELECT invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account
    FROM invitation_summaries
    WHERE outcome IN ('open', 'declined')
      AND project = $1
      AND ($2::TEXT IS NULL OR invitation < $2)
    ORDER BY invitation DESC
    LIMIT $3
";

const OPEN_TO: &str = "
    SELECT invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account
    FROM invitation_summaries
    WHERE email = $1 AND outcome = 'open'
    ORDER BY invitation DESC
";

const OPEN_INTO: &str = "
    SELECT DISTINCT email
    FROM invitation_summaries
    WHERE project = $1 AND outcome = 'open'
    ORDER BY email
";

const WITH_DIGEST: &str = "
    SELECT invitation, version, email, issued_at, until, outcome, declined_for, retire_after, project, project_role, issued_by, digest, for_account
    FROM invitation_summaries
    WHERE digest = $1
";

const DUE_FOR_RETIRING: &str = "
    SELECT invitation
    FROM invitation_summaries
    WHERE retire_after < $1
    ORDER BY retire_after
    LIMIT $2
";

const FORGET: &str = "DELETE FROM invitation_summaries WHERE invitation = $1";

const LAY_INVITATION_TOMBSTONE: &str = "INSERT INTO invitation_tombstones (invitation, laid_at) VALUES ($1, $2) ON CONFLICT DO NOTHING";

const FORGET_OLD_INVITATION_TOMBSTONES: &str = "
    DELETE FROM invitation_tombstones WHERE invitation IN (
        SELECT invitation FROM invitation_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, invitation
        LIMIT $2
    )
";

const REMEMBER_PERSON: &str = "
    INSERT INTO people (account, name, email)
    VALUES ($1, $2, $3)
    ON CONFLICT (account) DO UPDATE
    SET name = EXCLUDED.name, email = EXCLUDED.email
";

const PEOPLE: &str = "
    SELECT account, name, email
    FROM people
    WHERE account = ANY($1)
    ORDER BY account
";

const FORGET_PERSON: &str = "DELETE FROM people WHERE account = $1";

const REMEMBER_PROJECT_NAME: &str = "
    INSERT INTO project_names (project, version, name)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM project_tombstones WHERE project = $1)
    ON CONFLICT (project) DO UPDATE
    SET version = EXCLUDED.version, name = EXCLUDED.name
    WHERE project_names.version < EXCLUDED.version
";

const PROJECT_NAMES: &str = "
    SELECT project, version, name
    FROM project_names
    WHERE project = ANY($1)
    ORDER BY project
";

const LAY_PROJECT_TOMBSTONE: &str =
    "INSERT INTO project_tombstones (project, laid_at) VALUES ($1, $2) ON CONFLICT DO NOTHING";

const FORGET_PROJECT_NAME: &str = "DELETE FROM project_names WHERE project = $1";

const FORGET_PROJECT_TRASH: &str = "DELETE FROM project_trash WHERE project = $1";

const REMEMBER_PROJECT_TRASH: &str = "
    INSERT INTO project_trash (project, version, in_the_trash)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM project_tombstones WHERE project = $1)
    ON CONFLICT (project) DO UPDATE
    SET version = excluded.version, in_the_trash = excluded.in_the_trash
    WHERE project_trash.version < excluded.version
";

const IN_THE_TRASH: &str = "SELECT in_the_trash FROM project_trash WHERE project = $1";

const HAS_PROJECT_TOMBSTONE: &str =
    "SELECT EXISTS (SELECT 1 FROM project_tombstones WHERE project = $1)";

const FORGET_OLD_PROJECT_TOMBSTONES: &str = "
    DELETE FROM project_tombstones WHERE project IN (
        SELECT project FROM project_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, project
        LIMIT $2
    )
";

const LEDGER: &str = "_sqlx_migrations_invitation_summaries";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

pub struct PostgresInvitationCatalog {
    pool: PgPool,
}

impl PostgresInvitationCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

const DRAW_KEY: &str =
    "INSERT INTO token_key (only_one, key) VALUES (TRUE, $1) ON CONFLICT (only_one) DO NOTHING";

const KEPT_KEY: &str = "SELECT key FROM token_key";

pub struct PostgresTokenKeys {
    pool: PgPool,
}

impl PostgresTokenKeys {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TokenKeys for PostgresTokenKeys {
    async fn key(&self) -> Result<TokenKey, CatalogError> {
        let kept: Option<Vec<u8>> = sqlx::query_scalar(KEPT_KEY)
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?;
        let kept = match kept {
            Some(kept) => kept,
            None => {
                let drawn = TokenKey::drawn();
                transacting::postgres::retried(|| {
                    sqlx::query(DRAW_KEY)
                        .bind(drawn.as_bytes())
                        .execute(&self.pool)
                })
                .await
                .map_err(CatalogError::backend)?;
                sqlx::query_scalar(KEPT_KEY)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(CatalogError::backend)?
            }
        };

        TokenKey::kept(&kept)
            .ok_or_else(|| CatalogError::Backend("the token key kept is not 32 bytes".into()))
    }
}

fn to_summary(row: &PgRow) -> Result<InvitationSummary, CatalogError> {
    let invitation: String = row.try_get("invitation").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let email: String = row.try_get("email").map_err(CatalogError::backend)?;
    let issued_at: OffsetDateTime = row.try_get("issued_at").map_err(CatalogError::backend)?;
    let until: OffsetDateTime = row.try_get("until").map_err(CatalogError::backend)?;
    let kept: String = row.try_get("outcome").map_err(CatalogError::backend)?;
    let declined_for: Option<String> =
        row.try_get("declined_for").map_err(CatalogError::backend)?;
    let project: Option<String> = row.try_get("project").map_err(CatalogError::backend)?;
    let project_role: Option<String> =
        row.try_get("project_role").map_err(CatalogError::backend)?;
    let issued_by: Option<String> = row.try_get("issued_by").map_err(CatalogError::backend)?;
    let for_account: Option<String> = row.try_get("for_account").map_err(CatalogError::backend)?;
    let digest: String = row.try_get("digest").map_err(CatalogError::backend)?;
    let retire_after: OffsetDateTime =
        row.try_get("retire_after").map_err(CatalogError::backend)?;

    Ok(InvitationSummary {
        id: invitation.parse().map_err(CatalogError::backend)?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        to: EmailAddress::new(&email).map_err(CatalogError::backend)?,
        digest: InvitationTokenDigest::kept(digest),
        scope: scope::read(project, project_role.as_deref())?,
        for_account: for_account.map(AccountId::from),
        issued_by: issued_by.map(AccountId::from),
        issued_at,
        until,
        outcome: outcome::read(&kept, declined_for.as_deref())?,
        retire_after,
    })
}

#[async_trait]
impl InvitationCatalog for PostgresInvitationCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &InvitationSummary,
    ) -> Result<(), CatalogError> {
        let (kept, declined_for) = outcome::written(summary.outcome);
        let (project, project_role) = scope::written(&summary.scope);

        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(CatalogError::backend)?)
            .bind(summary.to.as_str())
            .bind(summary.issued_at)
            .bind(summary.until)
            .bind(kept)
            .bind(declined_for)
            .bind(summary.retire_after)
            .bind(project)
            .bind(project_role)
            .bind(summary.issued_by.as_ref().map(AccountId::as_str))
            .bind(summary.digest.as_str())
            .bind(summary.for_account.as_ref().map(AccountId::as_str))
            .execute(connection(transaction).map_err(CatalogError::backend)?)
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
            .bind(now)
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        due.iter()
            .map(|invitation| invitation.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_INVITATION_TOMBSTONE)
            .bind(invitation.to_string())
            .bind(at)
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(invitation.to_string())
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_invitation_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_INVITATION_TOMBSTONES)
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn remember_person(
        &self,
        transaction: &mut Transaction,
        person: &Person,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_PERSON)
            .bind(person.account.as_str())
            .bind(&person.name)
            .bind(person.email.as_str())
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_person(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_PERSON)
            .bind(account.as_str())
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn people(&self, accounts: &[AccountId]) -> Result<Vec<Person>, CatalogError> {
        let asked: Vec<&str> = accounts.iter().map(AccountId::as_str).collect();
        let found = sqlx::query(PEOPLE)
            .bind(asked)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(person_in).collect()
    }

    async fn remember_project_name(
        &self,
        transaction: &mut Transaction,
        named: &ProjectName,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_PROJECT_NAME)
            .bind(named.project.as_str())
            .bind(i64::try_from(named.version.count()).map_err(CatalogError::backend)?)
            .bind(&named.name)
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn lay_project_tombstone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(LAY_PROJECT_TOMBSTONE)
            .bind(project.as_str())
            .bind(at)
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_PROJECT_NAME)
            .bind(project.as_str())
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(FORGET_PROJECT_TRASH)
            .bind(project.as_str())
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn has_project_tombstone(&self, project: &ProjectLink) -> Result<bool, CatalogError> {
        sqlx::query_scalar(HAS_PROJECT_TOMBSTONE)
            .bind(project.as_str())
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)
    }

    async fn forget_project_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_PROJECT_TOMBSTONES)
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_PROJECT_TRASH)
            .bind(project.as_str())
            .bind(i64::try_from(version.count()).map_err(CatalogError::backend)?)
            .bind(in_the_trash)
            .execute(connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn is_in_the_trash(&self, project: &ProjectLink) -> Result<bool, CatalogError> {
        let kept: Option<bool> = sqlx::query_scalar(IN_THE_TRASH)
            .bind(project.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.unwrap_or(false))
    }

    async fn project_names(
        &self,
        projects: &[ProjectLink],
    ) -> Result<Vec<ProjectName>, CatalogError> {
        let asked: Vec<&str> = projects.iter().map(ProjectLink::as_str).collect();
        let found = sqlx::query(PROJECT_NAMES)
            .bind(asked)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(project_name_in).collect()
    }
}

fn project_name_in(row: &PgRow) -> Result<ProjectName, CatalogError> {
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;

    Ok(ProjectName {
        project: ProjectLink::from(project),
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        name: row.try_get("name").map_err(CatalogError::backend)?,
    })
}

fn person_in(row: &PgRow) -> Result<Person, CatalogError> {
    let account: String = row.try_get("account").map_err(CatalogError::backend)?;
    let email: String = row.try_get("email").map_err(CatalogError::backend)?;

    Ok(Person {
        account: AccountId::from(account),
        name: row.try_get("name").map_err(CatalogError::backend)?,
        email: EmailAddress::new(&email).map_err(CatalogError::backend)?,
    })
}

#[cfg(test)]
mod ledger_tests {
    use super::*;

    #[test]
    fn the_list_keeps_a_ledger_of_its_own_beside_the_events_one() {
        // expect: the list keeps a ledger of its own beside the events' one
        assert_eq!(migrations().table_name, LEDGER);
        assert_ne!(migrations().table_name, Migrator::DEFAULT.table_name);
    }
}
