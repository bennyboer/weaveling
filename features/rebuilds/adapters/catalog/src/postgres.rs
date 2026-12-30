use async_trait::async_trait;
use rebuilds_core::{CatalogError, RebuildCatalog};
use rebuilds_support::ListRebuildDTO;
use sqlx::migrate::Migrator;
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use transactions::Transaction;
use transactions::postgres;

const KEEP: &str = "
    INSERT INTO list_rebuilds (list, feature, running, changes, rebuild)
    VALUES ($1, $2, $3, $4, $5)
    ON CONFLICT (list) DO UPDATE
    SET feature = excluded.feature, running = excluded.running,
        changes = excluded.changes, rebuild = excluded.rebuild
    WHERE list_rebuilds.changes < excluded.changes
";

const ALL: &str = "SELECT rebuild FROM list_rebuilds ORDER BY feature, list";

const OF: &str = "SELECT rebuild FROM list_rebuilds WHERE list = $1";

const RUNNING: &str = "SELECT count(*) FROM list_rebuilds WHERE running";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

pub struct PostgresRebuildCatalog {
    pool: PgPool,
}

impl PostgresRebuildCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RebuildCatalog for PostgresRebuildCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        rebuild: &ListRebuildDTO,
    ) -> Result<(), CatalogError> {
        sqlx::query(KEEP)
            .bind(&rebuild.list)
            .bind(&rebuild.feature)
            .bind(rebuild.is_running())
            .bind(i64::try_from(rebuild.changes).unwrap_or(i64::MAX))
            .bind(Json(rebuild))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn all(&self) -> Result<Vec<ListRebuildDTO>, CatalogError> {
        sqlx::query(ALL)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                row.try_get::<Json<ListRebuildDTO>, _>("rebuild")
                    .map(|Json(rebuild)| rebuild)
                    .map_err(CatalogError::backend)
            })
            .collect()
    }

    async fn of(&self, list: &str) -> Result<Option<ListRebuildDTO>, CatalogError> {
        sqlx::query(OF)
            .bind(list)
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .map(|row| {
                row.try_get::<Json<ListRebuildDTO>, _>("rebuild")
                    .map(|Json(rebuild)| rebuild)
                    .map_err(CatalogError::backend)
            })
            .transpose()
    }

    async fn running(&self) -> Result<u64, CatalogError> {
        let running: i64 = sqlx::query_scalar(RUNNING)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(u64::try_from(running).unwrap_or(0))
    }
}
