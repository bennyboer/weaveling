use assets_core::{AccountLimits, CatalogError};
use async_trait::async_trait;
use eventsourcing::AccountId;
use transactions::Transaction;
use transactions::sqlite;

const LIMIT_OF: &str = "SELECT most FROM asset_account_limits WHERE account = ?1";

const GIVE: &str = "
    INSERT INTO asset_account_limits (account, most) VALUES (?1, ?2)
    ON CONFLICT (account) DO UPDATE SET most = excluded.most
";

const TAKE_BACK: &str = "DELETE FROM asset_account_limits WHERE account = ?1";

/// The limits an operator gave to single accounts, stored in Sqlite.
/// They are stored next to the assets, in the catalog's own schema.
#[derive(Debug, Default)]
pub struct SqliteAccountLimits;

impl SqliteAccountLimits {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl AccountLimits for SqliteAccountLimits {
    async fn limit_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Option<u64>, CatalogError> {
        sqlx::query_scalar::<_, i64>(LIMIT_OF)
            .bind(account.to_string())
            .fetch_optional(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .map(|most| u64::try_from(most).map_err(CatalogError::backend))
            .transpose()
    }

    async fn give(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        most: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(GIVE)
            .bind(account.to_string())
            .bind(crate::kept::to_size_column(most)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn take_back(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError> {
        sqlx::query(TAKE_BACK)
            .bind(account.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use sqlx::SqlitePool;
    use test_harness::SqliteFixture;
    use transactions::{SqliteTransactions, Transactions};

    use super::*;
    use crate::account_limits_suite::Workbench;
    use crate::sqlite;

    struct OnSqlite {
        fixture: SqliteFixture,
        store: SqliteAccountLimits,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteAccountLimits;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("assets").await;
            sqlite::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                store: SqliteAccountLimits::new(),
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

    crate::account_limits_conformance_tests!(OnSqlite);
}
