use std::collections::HashMap;

use async_trait::async_trait;
use eventsourcing::AccountId;
use sqlx::migrate::Migrator;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::{AccountNameCatalog, AccountNameError};

const REMEMBER: &str = "
    INSERT INTO account_names (account, name)
    SELECT ?1, ?2
    WHERE NOT EXISTS (SELECT 1 FROM account_name_tombstones WHERE account = ?1)
    ON CONFLICT (account) DO UPDATE SET name = excluded.name
";

const LAY_TOMBSTONE: &str =
    "INSERT INTO account_name_tombstones (account, laid_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING";

const FORGET: &str = "DELETE FROM account_names WHERE account = ?1";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM account_name_tombstones WHERE account IN (
        SELECT account FROM account_name_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, account
        LIMIT ?2
    )
";

const NAMES_OF: &str =
    "SELECT account, name FROM account_names WHERE account IN (SELECT value FROM json_each(?1))";

const LEDGER: &str = "_sqlx_migrations_account_names";

/// The tables of the account names, with a ledger of their own beside the feature's.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// The names of the accounts, stored on SQLite in the feature's own database.
/// Updates are written in the listener's transaction and read on the feature's own pool.
pub struct SqliteAccountNames {
    pool: SqlitePool,
}

impl SqliteAccountNames {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AccountNameCatalog for SqliteAccountNames {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), AccountNameError> {
        sqlx::query(REMEMBER)
            .bind(account.as_str())
            .bind(name)
            .execute(sqlite::connection(transaction).map_err(AccountNameError::backend)?)
            .await
            .map_err(AccountNameError::backend)?;

        Ok(())
    }

    async fn forget_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), AccountNameError> {
        let connection = sqlite::connection(transaction).map_err(AccountNameError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(account.as_str())
            .bind(crate::in_microseconds(at))
            .execute(&mut *connection)
            .await
            .map_err(AccountNameError::backend)?;
        sqlx::query(FORGET)
            .bind(account.as_str())
            .execute(&mut *connection)
            .await
            .map_err(AccountNameError::backend)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountNameError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(crate::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(AccountNameError::backend)?)
            .await
            .map_err(AccountNameError::backend)?
            .rows_affected())
    }

    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountNameError> {
        let asked: Vec<&str> = accounts.iter().map(AccountId::as_str).collect();
        let asked = serde_json::to_string(&asked).expect("accounts are plain data");

        sqlx::query(NAMES_OF)
            .bind(asked)
            .fetch_all(&self.pool)
            .await
            .map_err(AccountNameError::backend)?
            .iter()
            .map(|row| {
                let account: String = row.try_get("account").map_err(AccountNameError::backend)?;
                let name: String = row.try_get("name").map_err(AccountNameError::backend)?;

                Ok((AccountId::from(account), name))
            })
            .collect()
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
        store: SqliteAccountNames,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteAccountNames;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("account_names").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                store: SqliteAccountNames::new(pool.clone()),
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
