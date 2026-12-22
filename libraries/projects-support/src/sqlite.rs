use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use eventsourcing::Version;
use sqlx::migrate::Migrator;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::{KnownProjects, ProjectNames, ProjectTrash, ProjectsError};

const REMEMBER_NAME: &str = "
    INSERT INTO known_projects (project, name, name_version)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (SELECT 1 FROM project_tombstones WHERE project = ?1)
    ON CONFLICT (project) DO UPDATE
    SET name = excluded.name, name_version = excluded.name_version
    WHERE known_projects.name_version IS NULL
       OR known_projects.name_version < excluded.name_version
";

const REMEMBER_TRASH: &str = "
    INSERT INTO known_projects (project, in_the_trash, trash_version)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (SELECT 1 FROM project_tombstones WHERE project = ?1)
    ON CONFLICT (project) DO UPDATE
    SET in_the_trash = excluded.in_the_trash, trash_version = excluded.trash_version
    WHERE known_projects.trash_version IS NULL
       OR known_projects.trash_version < excluded.trash_version
";

const LAY_TOMBSTONE: &str =
    "INSERT INTO project_tombstones (project, laid_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING";

const FORGET: &str = "DELETE FROM known_projects WHERE project = ?1";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM project_tombstones WHERE project IN (
        SELECT project FROM project_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, project
        LIMIT ?2
    )
";

const DELETED_AMONG: &str =
    "SELECT project FROM project_tombstones WHERE project IN (SELECT value FROM json_each(?1))";

const NAMES_OF: &str = "
    SELECT project, name FROM known_projects
    WHERE project IN (SELECT value FROM json_each(?1)) AND name IS NOT NULL
";

const IN_THE_TRASH_AMONG: &str = "
    SELECT project FROM known_projects
    WHERE project IN (SELECT value FROM json_each(?1)) AND in_the_trash = TRUE
";

const LEDGER: &str = "_sqlx_migrations_known_projects";

/// The tables of what is kept of the projects, with a ledger of their own beside the feature's.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// What a feature keeps of the projects, stored on SQLite in the feature's own database.
/// Updates are written in the listener's transaction. Questions are read in the caller's transaction, or on the feature's own pool.
pub struct SqliteKnownProjects {
    pool: SqlitePool,
}

impl SqliteKnownProjects {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

/// The projects asked for, as the statements take them.
fn asked(projects: &[&str]) -> String {
    serde_json::to_string(projects).expect("projects are plain data")
}

fn counted(version: Version) -> Result<i64, ProjectsError> {
    i64::try_from(version.count()).map_err(ProjectsError::backend)
}

#[async_trait]
impl KnownProjects for SqliteKnownProjects {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), ProjectsError> {
        sqlx::query(REMEMBER_NAME)
            .bind(project)
            .bind(name)
            .bind(counted(version)?)
            .execute(sqlite::connection(transaction).map_err(ProjectsError::backend)?)
            .await
            .map_err(ProjectsError::backend)?;

        Ok(())
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        in_the_trash: bool,
        version: Version,
    ) -> Result<(), ProjectsError> {
        sqlx::query(REMEMBER_TRASH)
            .bind(project)
            .bind(in_the_trash)
            .bind(counted(version)?)
            .execute(sqlite::connection(transaction).map_err(ProjectsError::backend)?)
            .await
            .map_err(ProjectsError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), ProjectsError> {
        let connection = sqlite::connection(transaction).map_err(ProjectsError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(project)
            .bind(crate::in_microseconds(at))
            .execute(&mut *connection)
            .await
            .map_err(ProjectsError::backend)?;
        sqlx::query(FORGET)
            .bind(project)
            .execute(&mut *connection)
            .await
            .map_err(ProjectsError::backend)?;

        Ok(())
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        Ok(sqlx::query_scalar::<_, String>(DELETED_AMONG)
            .bind(asked(projects))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(ProjectsError::backend)?)
            .await
            .map_err(ProjectsError::backend)?
            .into_iter()
            .collect())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ProjectsError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(crate::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(ProjectsError::backend)?)
            .await
            .map_err(ProjectsError::backend)?
            .rows_affected())
    }
}

#[async_trait]
impl ProjectNames for SqliteKnownProjects {
    async fn names_of(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashMap<String, String>, ProjectsError> {
        sqlx::query(NAMES_OF)
            .bind(asked(projects))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(ProjectsError::backend)?)
            .await
            .map_err(ProjectsError::backend)?
            .iter()
            .map(|row| {
                let project: String = row.try_get("project").map_err(ProjectsError::backend)?;
                let name: String = row.try_get("name").map_err(ProjectsError::backend)?;

                Ok((project, name))
            })
            .collect()
    }
}

#[async_trait]
impl ProjectTrash for SqliteKnownProjects {
    async fn in_the_trash_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        Ok(sqlx::query_scalar::<_, String>(IN_THE_TRASH_AMONG)
            .bind(asked(projects))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(ProjectsError::backend)?)
            .await
            .map_err(ProjectsError::backend)?
            .into_iter()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::SqliteFixture;
    use transacting::{SqliteTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct OnSqlite {
        fixture: SqliteFixture,
        store: SqliteKnownProjects,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteKnownProjects;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("known_projects").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                store: SqliteKnownProjects::new(pool.clone()),
                transactions: SqliteTransactions::new(pool),
            }
        }

        fn store(&self) -> &Self::Store {
            &self.store
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::conformance_tests!(OnSqlite);
}
