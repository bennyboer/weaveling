use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use eventsourcing::Version;
use sqlx::migrate::Migrator;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::postgres;

use crate::{KnownProjects, ProjectNames, ProjectTrash, ProjectsError};

const REMEMBER_NAME: &str = "
    INSERT INTO known_projects (project, name, name_version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM project_tombstones WHERE project = $1)
    ON CONFLICT (project) DO UPDATE
    SET name = excluded.name, name_version = excluded.name_version
    WHERE known_projects.name_version IS NULL
       OR known_projects.name_version < excluded.name_version
";

const REMEMBER_TRASH: &str = "
    INSERT INTO known_projects (project, in_the_trash, trash_version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM project_tombstones WHERE project = $1)
    ON CONFLICT (project) DO UPDATE
    SET in_the_trash = excluded.in_the_trash, trash_version = excluded.trash_version
    WHERE known_projects.trash_version IS NULL
       OR known_projects.trash_version < excluded.trash_version
";

const LAY_TOMBSTONE: &str =
    "INSERT INTO project_tombstones (project, laid_at) VALUES ($1, $2) ON CONFLICT DO NOTHING";

const FORGET: &str = "DELETE FROM known_projects WHERE project = $1";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM project_tombstones WHERE project IN (
        SELECT project FROM project_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, project
        LIMIT $2
    )
";

const DELETED_AMONG: &str = "SELECT project FROM project_tombstones WHERE project = ANY($1)";

const NAMES_OF: &str = "
    SELECT project, name FROM known_projects
    WHERE project = ANY($1) AND name IS NOT NULL
";

const IN_THE_TRASH_AMONG: &str = "
    SELECT project FROM known_projects
    WHERE project = ANY($1) AND in_the_trash = TRUE
";

const LEDGER: &str = "_sqlx_migrations_known_projects";

/// The tables of what is kept of the projects, with a ledger of their own beside the feature's.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// What a feature keeps of the projects, stored on PostgreSQL in the feature's own database.
/// Updates are written in the listener's transaction. Questions are read in the caller's transaction, or on the feature's own pool.
pub struct PostgresKnownProjects {
    pool: PgPool,
}

impl PostgresKnownProjects {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The projects asked for, as the statements take them.
fn asked<'a>(projects: &[&'a str]) -> Vec<&'a str> {
    projects.to_vec()
}

fn counted(version: Version) -> Result<i64, ProjectsError> {
    i64::try_from(version.count()).map_err(ProjectsError::backend)
}

#[async_trait]
impl KnownProjects for PostgresKnownProjects {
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
            .execute(postgres::connection(transaction).map_err(ProjectsError::backend)?)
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
            .execute(postgres::connection(transaction).map_err(ProjectsError::backend)?)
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
        let connection = postgres::connection(transaction).map_err(ProjectsError::backend)?;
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
            .fetch_all(postgres::reader(within, &self.pool).map_err(ProjectsError::backend)?)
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
            .execute(postgres::connection(transaction).map_err(ProjectsError::backend)?)
            .await
            .map_err(ProjectsError::backend)?
            .rows_affected())
    }
}

#[async_trait]
impl ProjectNames for PostgresKnownProjects {
    async fn names_of(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashMap<String, String>, ProjectsError> {
        sqlx::query(NAMES_OF)
            .bind(asked(projects))
            .fetch_all(postgres::reader(within, &self.pool).map_err(ProjectsError::backend)?)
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
impl ProjectTrash for PostgresKnownProjects {
    async fn in_the_trash_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        Ok(sqlx::query_scalar::<_, String>(IN_THE_TRASH_AMONG)
            .bind(asked(projects))
            .fetch_all(postgres::reader(within, &self.pool).map_err(ProjectsError::backend)?)
            .await
            .map_err(ProjectsError::backend)?
            .into_iter()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;
    use transacting::{PostgresTransactions, Transactions, Tried};

    use super::*;
    use crate::suite::Workbench;

    struct OnPostgres {
        fixture: PostgresFixture,
        store: PostgresKnownProjects,
        transactions: PostgresTransactions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Store = PostgresKnownProjects;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool: PgPool = fixture.create_schema("known_projects").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                store: PostgresKnownProjects::new(pool.clone()),
                transactions: PostgresTransactions::new(pool),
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

    crate::conformance_tests!(OnPostgres);

    async fn burying_while(bench: &OnPostgres, project: &str, remembering: Transaction) {
        tokio::join!(
            async {
                transacting::retrying!(&bench.transactions, |burying| {
                    bench
                        .store
                        .forget(burying, project, OffsetDateTime::UNIX_EPOCH)
                        .await
                        .map_err(Tried::Refused)
                })
                .expect("forgetting should succeed");
            },
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                match remembering.finish().await {
                    Ok(()) | Err(transacting::Failure::LostRace) => {}
                    Err(failed) => panic!("committing should succeed or lose the race: {failed:?}"),
                }
            }
        );
    }

    #[tokio::test]
    async fn a_project_deleted_while_its_name_is_under_way_keeps_no_name() {
        // given: a project's name under way
        let bench = OnPostgres::setup().await;
        let mut naming = bench
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        bench
            .store
            .remember_name(&mut naming, "project_loom", "The Loom", Version::of(1))
            .await
            .expect("remembering should succeed");

        // when: the project is deleted meanwhile
        burying_while(&bench, "project_loom", naming).await;

        // then: it has no name
        assert_eq!(
            bench
                .store
                .name_of(None, "project_loom")
                .await
                .expect("asking should succeed"),
            None,
            "a deletion that did not wait for the name under way would leave it, for a project that is gone"
        );
        bench.cleanup().await;
    }

    #[tokio::test]
    async fn a_project_deleted_while_its_trashing_is_under_way_is_in_no_trash() {
        // given: a project's trashing under way
        let bench = OnPostgres::setup().await;
        let mut trashing = bench
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        bench
            .store
            .remember_trash(&mut trashing, "project_loom", true, Version::of(2))
            .await
            .expect("remembering should succeed");

        // when: the project is deleted meanwhile
        burying_while(&bench, "project_loom", trashing).await;

        // then: it is in no trash
        assert!(
            !bench
                .store
                .is_in_the_trash(None, "project_loom")
                .await
                .expect("asking should succeed"),
            "a deletion that did not wait for the trashing under way would leave it, for a project that is gone"
        );
        bench.cleanup().await;
    }
}
