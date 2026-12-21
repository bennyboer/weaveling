use async_trait::async_trait;
use clock::text;
use eventsourcing::{AccountId, Version};
use members_core::{
    CatalogError, Leaving, Membership, MembershipCatalog, Person, Pictured, ProjectLink,
    ProjectMembers, Role,
};
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::role;

const CLAIM: &str = "
    INSERT INTO project_member_lists (project, version)
    VALUES (?1, ?2)
    ON CONFLICT (project) DO UPDATE
    SET version = excluded.version
    WHERE project_member_lists.version < excluded.version
";

const CLEAR: &str = "DELETE FROM memberships WHERE project = ?1";

const ADD: &str = "INSERT INTO memberships (project, account, role) VALUES (?1, ?2, ?3)";

const ROLE_OF: &str = "SELECT role FROM memberships WHERE project = ?1 AND account = ?2";

const MEMBERSHIPS_OF: &str = "
    SELECT project, role
    FROM memberships
    WHERE account = ?1
    ORDER BY project
";

const FORGET_PERSON: &str = "DELETE FROM people WHERE account = ?1";

const REMEMBER_PERSON: &str = "
    INSERT INTO people (account, name, email)
    VALUES (?1, ?2, ?3)
    ON CONFLICT (account) DO UPDATE
    SET name = excluded.name, email = excluded.email
";

const PERSON: &str = "SELECT account, name, email FROM people WHERE account = ?1";

const REMEMBER_TRASH: &str = "
    INSERT INTO project_trash (project, version, in_the_trash)
    VALUES (?1, ?2, ?3)
    ON CONFLICT (project) DO UPDATE
    SET version = excluded.version, in_the_trash = excluded.in_the_trash
    WHERE project_trash.version < excluded.version
";

const FORGET_TRASH: &str = "DELETE FROM project_trash WHERE project = ?1";

const IN_THE_TRASH: &str = "SELECT in_the_trash FROM project_trash WHERE project = ?1";

const REMEMBER_LEAVING: &str = "
    INSERT INTO leaving_accounts (account, version, until, settled_at)
    VALUES (?1, ?2, ?3, ?4)
    ON CONFLICT (account) DO UPDATE
    SET version = excluded.version, until = excluded.until, settled_at = excluded.settled_at
    WHERE leaving_accounts.version < excluded.version
";

const FORGET_SETTLED_LEAVING: &str = "
    DELETE FROM leaving_accounts WHERE account IN (
        SELECT account FROM leaving_accounts
        WHERE settled_at < ?1
        ORDER BY settled_at, account
        LIMIT ?2
    )
";

const LEAVING_ONE: &str = "
    SELECT account, until
    FROM leaving_accounts
    WHERE account = ?1 AND until IS NOT NULL
";

const REMEMBER_PICTURE: &str = "
    INSERT INTO pictures (account, version, picture, settled_at)
    VALUES (?1, ?2, ?3, ?4)
    ON CONFLICT (account) DO UPDATE
    SET version = excluded.version, picture = excluded.picture, settled_at = excluded.settled_at
    WHERE pictures.version < excluded.version
";

const FORGET_SETTLED_PICTURES: &str = "
    DELETE FROM pictures WHERE account IN (
        SELECT account FROM pictures
        WHERE settled_at < ?1
        ORDER BY settled_at, account
        LIMIT ?2
    )
";

const PICTURE_ONE: &str = "
    SELECT picture
    FROM pictures
    WHERE account = ?1 AND picture IS NOT NULL
";

const LEDGER: &str = "_sqlx_migrations_memberships";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

pub struct SqliteMembershipCatalog {
    pool: SqlitePool,
}

impl SqliteMembershipCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MembershipCatalog for SqliteMembershipCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        members: &ProjectMembers,
    ) -> Result<(), CatalogError> {
        let claimed = sqlx::query(CLAIM)
            .bind(members.project.as_str())
            .bind(i64::try_from(members.version.count()).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        if claimed.rows_affected() > 0 {
            sqlx::query(CLEAR)
                .bind(members.project.as_str())
                .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;
            for member in &members.members {
                sqlx::query(ADD)
                    .bind(members.project.as_str())
                    .bind(member.account.as_str())
                    .bind(role::to_column(member.role))
                    .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                    .await
                    .map_err(CatalogError::backend)?;
            }
        }

        Ok(())
    }

    async fn role_of(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        account: &AccountId,
    ) -> Result<Option<Role>, CatalogError> {
        let kept: Option<String> = sqlx::query_scalar(ROLE_OF)
            .bind(project.as_str())
            .bind(account.as_str())
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        kept.as_deref().map(role::read).transpose()
    }

    async fn memberships_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Vec<Membership>, CatalogError> {
        let found = sqlx::query(MEMBERSHIPS_OF)
            .bind(account.as_str())
            .fetch_all(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|row| {
                let project: String = row.try_get("project").map_err(CatalogError::backend)?;
                let kept: String = row.try_get("role").map_err(CatalogError::backend)?;

                Ok(Membership {
                    project: ProjectLink::from(project),
                    role: role::read(&kept)?,
                })
            })
            .collect()
    }

    async fn remember_person(
        &self,
        transaction: &mut Transaction,
        person: &Person,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_PERSON)
            .bind(person.account.as_str())
            .bind(&person.name)
            .bind(&person.email)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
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
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn people(&self, accounts: &[AccountId]) -> Result<Vec<Person>, CatalogError> {
        let mut found = Vec::new();
        for account in accounts {
            let row = sqlx::query(PERSON)
                .bind(account.as_str())
                .fetch_optional(&self.pool)
                .await
                .map_err(CatalogError::backend)?;
            if let Some(row) = row {
                found.push(person_in(&row)?);
            }
        }
        found.sort_by(|one, other| one.account.as_str().cmp(other.account.as_str()));

        Ok(found)
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_TRASH)
            .bind(project.as_str())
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
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_TRASH)
            .bind(project.as_str())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn is_in_the_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError> {
        let kept: Option<bool> = sqlx::query_scalar(IN_THE_TRASH)
            .bind(project.as_str())
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(kept.unwrap_or(false))
    }

    async fn remember_leaving(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        until: Option<OffsetDateTime>,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_LEAVING)
            .bind(account.as_str())
            .bind(i64::try_from(version.count()).map_err(CatalogError::backend)?)
            .bind(until.map(text::serialize))
            .bind(until.is_none().then(|| text::to_text(at)))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_leaving_settled_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_SETTLED_LEAVING)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn leaving(&self, accounts: &[AccountId]) -> Result<Vec<Leaving>, CatalogError> {
        let mut found = Vec::new();
        for account in accounts {
            let row = sqlx::query(LEAVING_ONE)
                .bind(account.as_str())
                .fetch_optional(&self.pool)
                .await
                .map_err(CatalogError::backend)?;
            if let Some(row) = row {
                let until: String = row.try_get("until").map_err(CatalogError::backend)?;
                found.push(Leaving {
                    account: account.clone(),
                    until: text::read(&until).ok_or_else(|| {
                        CatalogError::Backend(
                            format!("until holds {until:?}, which is no time").into(),
                        )
                    })?,
                });
            }
        }
        found.sort_by(|one, other| one.account.as_str().cmp(other.account.as_str()));

        Ok(found)
    }

    async fn remember_picture(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        picture: Option<&str>,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_PICTURE)
            .bind(account.as_str())
            .bind(i64::try_from(version.count()).map_err(CatalogError::backend)?)
            .bind(picture)
            .bind(picture.is_none().then(|| text::to_text(at)))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_pictures_settled_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_SETTLED_PICTURES)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn pictures(&self, accounts: &[AccountId]) -> Result<Vec<Pictured>, CatalogError> {
        let mut found = Vec::new();
        for account in accounts {
            let picture: Option<String> = sqlx::query_scalar(PICTURE_ONE)
                .bind(account.as_str())
                .fetch_optional(&self.pool)
                .await
                .map_err(CatalogError::backend)?;
            if let Some(picture) = picture {
                found.push(Pictured {
                    account: account.clone(),
                    picture,
                });
            }
        }
        found.sort_by(|one, other| one.account.as_str().cmp(other.account.as_str()));

        Ok(found)
    }
}

fn person_in(row: &SqliteRow) -> Result<Person, CatalogError> {
    let account: String = row.try_get("account").map_err(CatalogError::backend)?;

    Ok(Person {
        account: AccountId::from(account),
        name: row.try_get("name").map_err(CatalogError::backend)?,
        email: row.try_get("email").map_err(CatalogError::backend)?,
    })
}
