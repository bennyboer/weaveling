use accounts_core::{
    AccountCatalog, AccountId, AccountName, AccountSummary, CatalogError, DeletionAskedBy,
    EmailAddress, InProject, PendingDeletion,
};
use async_trait::async_trait;
use clock::text;
use eventsourcing::Version;
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::locks;

const REMEMBER: &str = "
    INSERT INTO account_summaries
        (account, version, name, email, verified, operator, signed_up_at, locks, second_factor,
         deletion_until, deletion_asked_by)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
    ON CONFLICT (account) DO UPDATE
    SET version      = excluded.version,
        name         = excluded.name,
        email        = excluded.email,
        verified     = excluded.verified,
        operator     = excluded.operator,
        signed_up_at = excluded.signed_up_at,
        locks        = excluded.locks,
        second_factor = excluded.second_factor,
        deletion_until = excluded.deletion_until,
        deletion_asked_by = excluded.deletion_asked_by
    WHERE account_summaries.version < excluded.version
";

const LISTED_AFTER: &str = "
    SELECT account, version, name, email, verified, operator, signed_up_at, second_factor,
           deletion_until, deletion_asked_by, locks
    FROM account_summaries
    WHERE ?1 IS NULL OR account < ?1
    ORDER BY account DESC
    LIMIT ?2
";

const FORGET_SUMMARY: &str = "DELETE FROM account_summaries WHERE account = ?1";

const FORGET_HOLDINGS: &str = "DELETE FROM project_holdings WHERE account = ?1";

const OWNER: &str = "owner";
const HOLDER: &str = "holder";
const OPERATOR: &str = "operator";
const MEMBER: &str = "member";

const REMEMBER_HOLDING: &str = "
    INSERT INTO project_holdings (project, account, version, held, gone_at)
    VALUES (?1, ?2, ?3, ?4, ?5)
    ON CONFLICT (project, account) DO UPDATE
    SET version = excluded.version, held = excluded.held, gone_at = excluded.gone_at
    WHERE project_holdings.version < excluded.version
";

const REMEMBER_DISBANDED: &str = "
    INSERT INTO disbanded_projects (project, version, laid_at)
    VALUES (?1, ?2, ?3)
    ON CONFLICT (project) DO NOTHING
";

const OLD_DISBANDED: &str = "
    SELECT project FROM disbanded_projects
    WHERE laid_at < ?1
    ORDER BY laid_at, project
    LIMIT ?2
";

const FORGET_HOLDINGS_IN_OLD_DISBANDED: &str = "
    DELETE FROM project_holdings WHERE project IN (
        SELECT project FROM disbanded_projects
        WHERE laid_at < ?1
        ORDER BY laid_at, project
        LIMIT ?2
    )
";

const FORGET_OLD_DISBANDED: &str = "
    DELETE FROM disbanded_projects WHERE project IN (
        SELECT project FROM disbanded_projects
        WHERE laid_at < ?1
        ORDER BY laid_at, project
        LIMIT ?2
    )
";

const FORGET_OLD_GONE: &str = "
    DELETE FROM project_holdings WHERE (project, account) IN (
        SELECT project, account FROM project_holdings
        WHERE gone_at < ?1
        ORDER BY gone_at, project, account
        LIMIT ?2
    )
";

/// Whether two accounts are both in a project, neither disbanded nor in the trash.
const SHARE_A_PROJECT: &str = "
    SELECT EXISTS (
        SELECT 1
        FROM project_holdings mine
        JOIN project_holdings theirs ON theirs.project = mine.project
        WHERE mine.account = ?1 AND theirs.account = ?2
          AND mine.held IS NOT NULL AND theirs.held IS NOT NULL
          AND NOT EXISTS (SELECT 1 FROM disbanded_projects gone WHERE gone.project = mine.project)
          AND NOT EXISTS (
              SELECT 1 FROM trashed_projects t WHERE t.project = mine.project AND t.in_the_trash = 1
          )
    )
";

const PROJECTS_TO_HAND_OVER: &str = "
    SELECT mine.project
    FROM project_holdings mine
    WHERE mine.account = ?1 AND mine.held = 'owner'
      AND NOT EXISTS (SELECT 1 FROM disbanded_projects gone WHERE gone.project = mine.project)
      AND NOT EXISTS (
          SELECT 1 FROM trashed_projects t WHERE t.project = mine.project AND t.in_the_trash = 1
      )
      AND NOT EXISTS (
          SELECT 1 FROM project_holdings other
          WHERE other.project = mine.project AND other.account <> mine.account
            AND other.held = 'owner'
      )
      AND EXISTS (
          SELECT 1 FROM project_holdings other
          WHERE other.project = mine.project AND other.account <> mine.account
            AND other.held IS NOT NULL
      )
    ORDER BY mine.project
";

const REMEMBER_TRASH: &str = "
    INSERT INTO trashed_projects (project, version, in_the_trash)
    VALUES (?1, ?2, ?3)
    ON CONFLICT (project) DO UPDATE
    SET version = excluded.version, in_the_trash = excluded.in_the_trash
    WHERE trashed_projects.version < excluded.version
";

const FORGET_TRASH: &str = "
    INSERT INTO trashed_projects (project, version, in_the_trash, gone_at)
    VALUES (?1, ?2, FALSE, ?3)
    ON CONFLICT (project) DO UPDATE
    SET version = excluded.version, in_the_trash = FALSE, gone_at = excluded.gone_at
    WHERE trashed_projects.version < excluded.version
";

const FORGET_OLD_TRASH: &str = "
    DELETE FROM trashed_projects WHERE project IN (
        SELECT project FROM trashed_projects
        WHERE gone_at < ?1
        ORDER BY gone_at, project
        LIMIT ?2
    )
";

const IN_THE_TRASH: &str = "SELECT in_the_trash FROM trashed_projects WHERE project = ?1";

const LEDGER: &str = "_sqlx_migrations_account_summaries";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

pub struct SqliteAccountCatalog {
    pool: SqlitePool,
}

impl SqliteAccountCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn to_summary(row: &SqliteRow) -> Result<AccountSummary, CatalogError> {
    let account: String = row.try_get("account").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let name: String = row.try_get("name").map_err(CatalogError::backend)?;
    let email: String = row.try_get("email").map_err(CatalogError::backend)?;
    let signed_up_at: String = row.try_get("signed_up_at").map_err(CatalogError::backend)?;
    let kept_locks: String = row.try_get("locks").map_err(CatalogError::backend)?;
    let deletion_until = row
        .try_get::<Option<String>, _>("deletion_until")
        .map_err(CatalogError::backend)?
        .map(|until| {
            text::read(&until).ok_or_else(|| {
                CatalogError::Backend(
                    format!("deletion_until holds {until:?}, which is no time").into(),
                )
            })
        })
        .transpose()?;
    let deletion_asked_by: Option<String> = row
        .try_get("deletion_asked_by")
        .map_err(CatalogError::backend)?;

    Ok(AccountSummary {
        id: account.parse().map_err(CatalogError::backend)?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        name: AccountName::new(&name).map_err(CatalogError::backend)?,
        email: EmailAddress::new(&email).map_err(CatalogError::backend)?,
        verified: row.try_get("verified").map_err(CatalogError::backend)?,
        operator: row.try_get("operator").map_err(CatalogError::backend)?,
        second_factor: row
            .try_get("second_factor")
            .map_err(CatalogError::backend)?,
        signed_up_at: text::read(&signed_up_at).ok_or_else(|| {
            CatalogError::Backend(
                format!("signed_up_at holds {signed_up_at:?}, which is no time").into(),
            )
        })?,
        locks: locks::read(&kept_locks)?,
        deletion: deletion_until
            .zip(deletion_asked_by)
            .map(|(until, asked_by)| {
                Ok::<_, CatalogError>(PendingDeletion {
                    until,
                    asked_by: to_asked_by(&asked_by)?,
                })
            })
            .transpose()?,
    })
}

fn to_asked_by_name(asked_by: DeletionAskedBy) -> &'static str {
    match asked_by {
        DeletionAskedBy::Holder => HOLDER,
        DeletionAskedBy::Operator => OPERATOR,
    }
}

fn to_asked_by(named: &str) -> Result<DeletionAskedBy, CatalogError> {
    match named {
        HOLDER => Ok(DeletionAskedBy::Holder),
        OPERATOR => Ok(DeletionAskedBy::Operator),
        other => Err(CatalogError::Backend(
            format!("deletion_asked_by holds {other:?}, which names nobody who asks").into(),
        )),
    }
}

#[async_trait]
impl AccountCatalog for SqliteAccountCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &AccountSummary,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(CatalogError::backend)?)
            .bind(summary.name.as_str())
            .bind(summary.email.to_string())
            .bind(summary.verified)
            .bind(summary.operator)
            .bind(text::to_text(summary.signed_up_at))
            .bind(locks::to_column(&summary.locks))
            .bind(summary.second_factor)
            .bind(summary.deletion.map(|pending| text::to_text(pending.until)))
            .bind(
                summary
                    .deletion
                    .map(|pending| to_asked_by_name(pending.asked_by)),
            )
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn listed_after(
        &self,
        after: Option<&AccountId>,
        at_most: usize,
    ) -> Result<Vec<AccountSummary>, CatalogError> {
        let found = sqlx::query(LISTED_AFTER)
            .bind(after.map(ToString::to_string))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(to_summary).collect()
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError> {
        for forgetting in [FORGET_SUMMARY, FORGET_HOLDINGS] {
            sqlx::query(forgetting)
                .bind(account.to_string())
                .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;
        }

        Ok(())
    }

    async fn remember_holding(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        version: Version,
        held: Option<InProject>,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_HOLDING)
            .bind(project)
            .bind(account.to_string())
            .bind(i64::try_from(version.count()).map_err(CatalogError::backend)?)
            .bind(to_held_name(held))
            .bind(held.is_none().then(|| text::to_text(at)))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn remember_disbanded(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_DISBANDED)
            .bind(project)
            .bind(i64::try_from(version.count()).map_err(CatalogError::backend)?)
            .bind(text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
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
        let at_most = i64::try_from(at_most).map_err(CatalogError::backend)?;
        let disbanded = sqlx::query_scalar::<_, String>(OLD_DISBANDED)
            .bind(text::to_text(before))
            .bind(at_most)
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .len();
        for forgetting in [FORGET_HOLDINGS_IN_OLD_DISBANDED, FORGET_OLD_DISBANDED] {
            sqlx::query(forgetting)
                .bind(text::to_text(before))
                .bind(at_most)
                .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;
        }
        let gone = sqlx::query(FORGET_OLD_GONE)
            .bind(text::to_text(before))
            .bind(at_most)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected();
        let trash = sqlx::query(FORGET_OLD_TRASH)
            .bind(text::to_text(before))
            .bind(at_most)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected();

        Ok(u64::try_from(disbanded).map_err(CatalogError::backend)? + gone + trash)
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_TRASH)
            .bind(project)
            .bind(i64::try_from(version.count()).map_err(CatalogError::backend)?)
            .bind(in_the_trash)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_TRASH)
            .bind(project)
            .bind(i64::try_from(version.count()).map_err(CatalogError::backend)?)
            .bind(text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn is_in_the_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
    ) -> Result<bool, CatalogError> {
        let kept: Option<bool> = sqlx::query_scalar(IN_THE_TRASH)
            .bind(project)
            .fetch_optional(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.unwrap_or(false))
    }

    async fn projects_to_hand_over(
        &self,
        account: &AccountId,
    ) -> Result<Vec<String>, CatalogError> {
        sqlx::query_scalar(PROJECTS_TO_HAND_OVER)
            .bind(account.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)
    }

    async fn share_a_project(
        &self,
        one: &AccountId,
        other: &AccountId,
    ) -> Result<bool, CatalogError> {
        sqlx::query_scalar(SHARE_A_PROJECT)
            .bind(one.to_string())
            .bind(other.to_string())
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)
    }
}

fn to_held_name(held: Option<InProject>) -> Option<&'static str> {
    held.map(|held| match held {
        InProject::Owner => OWNER,
        InProject::Member => MEMBER,
    })
}

#[cfg(test)]
mod ledger_tests {
    use super::*;

    #[test]
    fn the_catalog_keeps_a_ledger_of_its_own_beside_the_secrets_one() {
        // expect: the catalog's migrations keep their own ledger
        assert_eq!(migrations().table_name, LEDGER);
        // and: not the default one
        assert_ne!(
            migrations().table_name,
            Migrator::DEFAULT.table_name,
            "the secrets already lay down a 0001 in the accounts database under the default ledger"
        );
    }
}
