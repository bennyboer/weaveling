use async_trait::async_trait;
use eventsourcing::AccountId;
use feedback_core::{CatalogError, Subject, WatchCatalog};
use sqlx::{Row, SqlitePool};
use transacting::Transaction;
use transacting::sqlite::connection;

use crate::kept::subject_columns;
use crate::sqlite::unreachable;

const FORGET_WATCHED: &str = "DELETE FROM watches WHERE account = ?1";

const WATCHED: &str = "INSERT INTO watches (account, subject_kind, subject_id) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING";

const WATCHERS_OF: &str = "SELECT account FROM watches WHERE subject_kind = ?1 AND subject_id = ?2";

/// Who watches what, kept beside the feedback.
pub struct SqliteWatchCatalog {
    pool: SqlitePool,
}

impl SqliteWatchCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl WatchCatalog for SqliteWatchCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        watched: &[Subject],
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_WATCHED)
            .bind(account.as_str())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;
        for subject in watched {
            let (kind, id) = subject_columns(subject);
            sqlx::query(WATCHED)
                .bind(account.as_str())
                .bind(kind)
                .bind(id)
                .execute(connection(transaction).map_err(unreachable)?)
                .await
                .map_err(unreachable)?;
        }

        Ok(())
    }

    async fn watchers_of(&self, subject: &Subject) -> Result<Vec<AccountId>, CatalogError> {
        let (kind, id) = subject_columns(subject);

        sqlx::query(WATCHERS_OF)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(|row| {
                let account: String = row.try_get("account").map_err(unreachable)?;

                Ok(AccountId::from(account))
            })
            .collect()
    }
}
