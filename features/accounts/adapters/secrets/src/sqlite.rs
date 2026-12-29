use accounts_core::{AccountId, SecretsError};
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use transactions::Transaction;
use transactions::sqlite;

mod email_addresses;
mod invitation_tickets;
mod key_ceremonies;
mod key_credentials;
mod operators;
mod passwords;
mod second_factors;
mod sessions;
mod verifications;

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/sqlite")
}

pub struct SqliteSecrets {
    pool: SqlitePool,
}

impl SqliteSecrets {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

async fn forget_rows_of(
    transaction: &mut Transaction,
    account: &AccountId,
    forgetting: &[&'static str],
) -> Result<(), SecretsError> {
    for query in forgetting.iter().copied() {
        sqlx::query(query)
            .bind(account.to_string())
            .execute(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;
    }

    Ok(())
}
