use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use speech::Language;
use sqlx::migrate::Migrator;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::{
    AccountAddresses, AccountLanguages, AccountNames, AccountPeople, AccountsError, KnownAccounts,
    Person,
};

const REMEMBER_NAME: &str = "
    INSERT INTO account_people (account, name)
    SELECT ?1, ?2
    WHERE NOT EXISTS (SELECT 1 FROM account_tombstones WHERE account = ?1)
    ON CONFLICT (account) DO UPDATE SET name = excluded.name
";

const TAKE_ADDRESS_FROM_OTHERS: &str = "
    UPDATE account_people SET email = NULL
    WHERE email = ?2 AND account <> ?1
      AND NOT EXISTS (SELECT 1 FROM account_tombstones WHERE account = ?1)
";

const REMEMBER_ADDRESS: &str = "
    INSERT INTO account_people (account, email)
    SELECT ?1, ?2
    WHERE NOT EXISTS (SELECT 1 FROM account_tombstones WHERE account = ?1)
    ON CONFLICT (account) DO UPDATE SET email = excluded.email
";

const REMEMBER_LANGUAGE: &str = "
    INSERT INTO account_people (account, language, language_version)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (SELECT 1 FROM account_tombstones WHERE account = ?1)
    ON CONFLICT (account) DO UPDATE
    SET language = excluded.language, language_version = excluded.language_version
    WHERE account_people.language_version IS NULL
       OR account_people.language_version < excluded.language_version
";

const LAY_TOMBSTONE: &str =
    "INSERT INTO account_tombstones (account, laid_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING";

const FORGET: &str = "DELETE FROM account_people WHERE account = ?1";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM account_tombstones WHERE account IN (
        SELECT account FROM account_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, account
        LIMIT ?2
    )
";

const DELETED_AMONG: &str =
    "SELECT account FROM account_tombstones WHERE account IN (SELECT value FROM json_each(?1))";

const NAMES_OF: &str = "
    SELECT account, name FROM account_people
    WHERE account IN (SELECT value FROM json_each(?1)) AND name IS NOT NULL
";

const ADDRESS_OF: &str =
    "SELECT email FROM account_people WHERE account = ?1 AND email IS NOT NULL";

const ACCOUNT_AT: &str = "SELECT account FROM account_people WHERE email = ?1";

const LANGUAGE_OF: &str =
    "SELECT language FROM account_people WHERE account = ?1 AND language IS NOT NULL";

const PEOPLE: &str = "
    SELECT account, name, email FROM account_people
    WHERE account IN (SELECT value FROM json_each(?1)) AND name IS NOT NULL AND email IS NOT NULL
    ORDER BY account
";

const LEDGER: &str = "_sqlx_migrations_account_people";

/// The tables of what is kept of the accounts, with a ledger of their own beside the feature's.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// What a feature keeps of the accounts, stored on SQLite in the feature's own database.
/// Updates are written in the listener's transaction. Questions are read in the caller's transaction, or on the feature's own pool.
pub struct SqliteAccountPeople {
    pool: SqlitePool,
}

impl SqliteAccountPeople {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

/// The accounts asked for, as the statements take them.
fn asked(accounts: &[AccountId]) -> String {
    let asked: Vec<&str> = accounts.iter().map(AccountId::as_str).collect();

    serde_json::to_string(&asked).expect("accounts are plain data")
}

fn read_address(raw: &str) -> Result<EmailAddress, AccountsError> {
    EmailAddress::new(raw).map_err(|_| AccountsError::Unreadable(format!("{raw:?} is no address")))
}

#[async_trait]
impl KnownAccounts for SqliteAccountPeople {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        name: &str,
    ) -> Result<(), AccountsError> {
        sqlx::query(REMEMBER_NAME)
            .bind(account.as_str())
            .bind(name)
            .execute(sqlite::connection(transaction).map_err(AccountsError::backend)?)
            .await
            .map_err(AccountsError::backend)?;

        Ok(())
    }

    async fn remember_address(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        address: &EmailAddress,
    ) -> Result<(), AccountsError> {
        let connection = sqlite::connection(transaction).map_err(AccountsError::backend)?;
        for statement in [TAKE_ADDRESS_FROM_OTHERS, REMEMBER_ADDRESS] {
            sqlx::query(statement)
                .bind(account.as_str())
                .bind(address.as_str())
                .execute(&mut *connection)
                .await
                .map_err(AccountsError::backend)?;
        }

        Ok(())
    }

    async fn remember_language(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        language: Language,
        version: Version,
    ) -> Result<(), AccountsError> {
        sqlx::query(REMEMBER_LANGUAGE)
            .bind(account.as_str())
            .bind(language.tag())
            .bind(i64::try_from(version.count()).map_err(AccountsError::backend)?)
            .execute(sqlite::connection(transaction).map_err(AccountsError::backend)?)
            .await
            .map_err(AccountsError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<(), AccountsError> {
        let connection = sqlite::connection(transaction).map_err(AccountsError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(account.as_str())
            .bind(crate::in_microseconds(at))
            .execute(&mut *connection)
            .await
            .map_err(AccountsError::backend)?;
        sqlx::query(FORGET)
            .bind(account.as_str())
            .execute(&mut *connection)
            .await
            .map_err(AccountsError::backend)?;

        Ok(())
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<HashSet<AccountId>, AccountsError> {
        Ok(sqlx::query_scalar::<_, String>(DELETED_AMONG)
            .bind(asked(accounts))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(AccountsError::backend)?)
            .await
            .map_err(AccountsError::backend)?
            .into_iter()
            .map(AccountId::from)
            .collect())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountsError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(crate::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(AccountsError::backend)?)
            .await
            .map_err(AccountsError::backend)?
            .rows_affected())
    }
}

#[async_trait]
impl AccountNames for SqliteAccountPeople {
    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountsError> {
        sqlx::query(NAMES_OF)
            .bind(asked(accounts))
            .fetch_all(&self.pool)
            .await
            .map_err(AccountsError::backend)?
            .iter()
            .map(|row| {
                let account: String = row.try_get("account").map_err(AccountsError::backend)?;
                let name: String = row.try_get("name").map_err(AccountsError::backend)?;

                Ok((AccountId::from(account), name))
            })
            .collect()
    }
}

#[async_trait]
impl AccountAddresses for SqliteAccountPeople {
    async fn address_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<EmailAddress>, AccountsError> {
        sqlx::query_scalar::<_, String>(ADDRESS_OF)
            .bind(account.as_str())
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(AccountsError::backend)?)
            .await
            .map_err(AccountsError::backend)?
            .map(|raw| read_address(&raw))
            .transpose()
    }

    async fn account_at(
        &self,
        within: Option<&mut Transaction>,
        address: &EmailAddress,
    ) -> Result<Option<AccountId>, AccountsError> {
        Ok(sqlx::query_scalar::<_, String>(ACCOUNT_AT)
            .bind(address.as_str())
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(AccountsError::backend)?)
            .await
            .map_err(AccountsError::backend)?
            .map(AccountId::from))
    }
}

#[async_trait]
impl AccountLanguages for SqliteAccountPeople {
    async fn language_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<Language>, AccountsError> {
        sqlx::query_scalar::<_, String>(LANGUAGE_OF)
            .bind(account.as_str())
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(AccountsError::backend)?)
            .await
            .map_err(AccountsError::backend)?
            .map(|tag| {
                Language::told(&tag)
                    .ok_or_else(|| AccountsError::Unreadable(format!("{tag:?} is no language")))
            })
            .transpose()
    }
}

#[async_trait]
impl AccountPeople for SqliteAccountPeople {
    async fn people(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<Vec<Person>, AccountsError> {
        sqlx::query(PEOPLE)
            .bind(asked(accounts))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(AccountsError::backend)?)
            .await
            .map_err(AccountsError::backend)?
            .iter()
            .map(|row| {
                let account: String = row.try_get("account").map_err(AccountsError::backend)?;
                let email: String = row.try_get("email").map_err(AccountsError::backend)?;

                Ok(Person {
                    account: AccountId::from(account),
                    name: row.try_get("name").map_err(AccountsError::backend)?,
                    email: read_address(&email)?,
                })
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
        store: SqliteAccountPeople,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteAccountPeople;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("account_people").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                store: SqliteAccountPeople::new(pool.clone()),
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
