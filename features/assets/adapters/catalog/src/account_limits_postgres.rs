use assets_core::{AccountLimits, CatalogError};
use async_trait::async_trait;
use eventsourcing::AccountId;
use transactions::Transaction;
use transactions::postgres;

const LIMIT_OF: &str = "SELECT most FROM asset_account_limits WHERE account = $1";

const GIVE: &str = "
    INSERT INTO asset_account_limits (account, most) VALUES ($1, $2)
    ON CONFLICT (account) DO UPDATE SET most = excluded.most
";

const TAKE_BACK: &str = "DELETE FROM asset_account_limits WHERE account = $1";

/// The limits an operator gave to single accounts, stored in Postgres.
/// They are stored next to the assets, in the catalog's own schema.
#[derive(Debug, Default)]
pub struct PostgresAccountLimits;

impl PostgresAccountLimits {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl AccountLimits for PostgresAccountLimits {
    async fn limit_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Option<u64>, CatalogError> {
        sqlx::query_scalar::<_, i64>(LIMIT_OF)
            .bind(account.to_string())
            .fetch_optional(postgres::connection(transaction).map_err(CatalogError::backend)?)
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
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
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
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use sqlx::PgPool;
    use test_harness::PostgresFixture;
    use transactions::{PostgresTransactions, Transactions};

    use super::*;
    use crate::account_limits_suite::Workbench;
    use crate::postgres;

    struct OnPostgres {
        fixture: PostgresFixture,
        store: PostgresAccountLimits,
        transactions: PostgresTransactions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Store = PostgresAccountLimits;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool: PgPool = fixture.create_schema("assets").await;
            postgres::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                store: PostgresAccountLimits::new(),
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

    crate::account_limits_conformance_tests!(OnPostgres);
}
