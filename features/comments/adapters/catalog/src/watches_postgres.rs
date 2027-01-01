use async_trait::async_trait;
use comments_core::{CatalogError, Subject, WatchCatalog};
use eventsourcing::AccountId;
use sqlx::{PgPool, Row};
use transactions::Transaction;
use transactions::postgres;

use crate::kept;

const FORGET_WATCHED: &str = "DELETE FROM watches WHERE account = $1";

const WATCHED: &str = "INSERT INTO watches (account, subject_kind, subject_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING";

const WATCHERS_OF: &str = "SELECT account FROM watches WHERE subject_kind = $1 AND subject_id = $2";

const IDS_AFTER: &str =
    "SELECT DISTINCT account FROM watches WHERE account > $1 ORDER BY account LIMIT $2";

const COUNT: &str = "SELECT count(DISTINCT account) FROM watches";

/// Who watches what, kept beside the comments.
pub struct PostgresWatchCatalog {
    pool: PgPool,
}

impl PostgresWatchCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl WatchCatalog for PostgresWatchCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        watched: &[Subject],
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_WATCHED)
            .bind(account.as_str())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        for subject in watched {
            let (kind, id) = kept::subjects::to_columns(subject);
            sqlx::query(WATCHED)
                .bind(account.as_str())
                .bind(kind)
                .bind(id)
                .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;
        }

        Ok(())
    }

    async fn watchers_of(&self, subject: &Subject) -> Result<Vec<AccountId>, CatalogError> {
        let (kind, id) = kept::subjects::to_columns(subject);

        sqlx::query(WATCHERS_OF)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let account: String = row.try_get("account").map_err(CatalogError::backend)?;

                Ok(AccountId::from(account))
            })
            .collect()
    }

    async fn ids_after(
        &self,
        after: Option<AccountId>,
        at_most: usize,
    ) -> Result<Vec<AccountId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(found.into_iter().map(AccountId::from).collect())
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }
}
