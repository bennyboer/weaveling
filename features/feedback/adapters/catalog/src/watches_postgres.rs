use async_trait::async_trait;
use eventsourcing::AccountId;
use feedback_core::{CatalogError, Subject, WatchCatalog};
use sqlx::{PgPool, Row};
use transacting::Transaction;

use crate::kept;

const FORGET_WATCHED: &str = "DELETE FROM watches WHERE account = $1";

const WATCHED: &str = "INSERT INTO watches (account, subject_kind, subject_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING";

const WATCHERS_OF: &str = "SELECT account FROM watches WHERE subject_kind = $1 AND subject_id = $2";

/// Who watches what, kept beside the feedback.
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
            .execute(transacting::postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        for subject in watched {
            let (kind, id) = kept::subjects::written(subject);
            sqlx::query(WATCHED)
                .bind(account.as_str())
                .bind(kind)
                .bind(id)
                .execute(
                    transacting::postgres::connection(transaction)
                        .map_err(CatalogError::backend)?,
                )
                .await
                .map_err(CatalogError::backend)?;
        }

        Ok(())
    }

    async fn watchers_of(&self, subject: &Subject) -> Result<Vec<AccountId>, CatalogError> {
        let (kind, id) = kept::subjects::written(subject);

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
}
