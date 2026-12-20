use async_trait::async_trait;
use guests_core::{CatalogError, ProjectLink, ProjectNameCatalog};
use sqlx::PgPool;
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::postgres;

const REMEMBER: &str = "
    INSERT INTO project_names (project, name, version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM project_name_tombstones WHERE project = $1)
    ON CONFLICT (project) DO UPDATE
    SET name = excluded.name, version = excluded.version
    WHERE project_names.version < excluded.version
";

const FORGET: &str = "DELETE FROM project_names WHERE project = $1";

const LAY_TOMBSTONE: &str = "
    INSERT INTO project_name_tombstones (project, laid_at) VALUES ($1, $2)
    ON CONFLICT (project) DO NOTHING
";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM project_name_tombstones WHERE project IN (
        SELECT project FROM project_name_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, project
        LIMIT $2
    )
";

const NAME_OF: &str = "SELECT name FROM project_names WHERE project = $1";

/// The names projects go by, on PostgreSQL.
pub struct PostgresProjectNameCatalog {
    pool: PgPool,
}

impl PostgresProjectNameCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ProjectNameCatalog for PostgresProjectNameCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER)
            .bind(project.as_str())
            .bind(name)
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let connection = postgres::connection(transaction).map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(project.as_str())
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(project.as_str())
            .bind(at)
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
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn name_of(&self, project: &ProjectLink) -> Result<Option<String>, CatalogError> {
        sqlx::query_scalar::<_, String>(NAME_OF)
            .bind(project.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;
    use transacting::{PostgresTransactions, Transactions};

    use super::*;
    use crate::postgres;
    use crate::project_names_suite::Workbench;

    struct OnPostgres {
        fixture: PostgresFixture,
        catalog: PostgresProjectNameCatalog,
        transactions: PostgresTransactions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Catalog = PostgresProjectNameCatalog;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool = fixture.create_schema("guests").await;
            postgres::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                transactions: PostgresTransactions::new(pool.clone()),
                catalog: PostgresProjectNameCatalog::new(pool),
            }
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::project_names_suite::project_names_conformance_tests!(OnPostgres);
}
