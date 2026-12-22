use async_trait::async_trait;
use blocks_core::{
    AddressDigest, BlockCatalog, BlockId, BlockSummary, BlockedBy, BlockedSubject, CatalogError,
    KnownAccounts,
};
use eventsourcing::AccountId;
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use crate::columns;

const OF: &str = "
    SELECT block, blocker_kind, blocker, subject_kind, subject, blocked_from FROM blocks
    WHERE blocker_kind = ?1 AND blocker = ?2 AND (?3 IS NULL OR block > ?3)
    ORDER BY block
    LIMIT ?4
";

const AGAINST: &str = "
    SELECT block, blocker_kind, blocker, subject_kind, subject, blocked_from FROM blocks
    WHERE subject_kind = ?1 AND subject = ?2 AND (?3 IS NULL OR block > ?3)
    ORDER BY block
    LIMIT ?4
";

const REMEMBER: &str = "
    INSERT INTO blocks (block, blocker_kind, blocker, subject_kind, subject, blocked_from)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6)
    ON CONFLICT (block) DO NOTHING
";

const FORGET: &str = "DELETE FROM blocks WHERE block = ?1";

const REMEMBER_LIFTED: &str = "
    INSERT INTO lifted_blocks (block, lifted_at) VALUES (?1, ?2)
    ON CONFLICT (block) DO UPDATE SET lifted_at = excluded.lifted_at
";

const FORGET_LIFTED: &str = "DELETE FROM lifted_blocks WHERE block = ?1";

const LIFTED_BEFORE: &str = "
    SELECT block FROM lifted_blocks
    WHERE lifted_at < ?1
    ORDER BY lifted_at, block
    LIMIT ?2
";

const REMEMBER_ACCOUNT: &str = "
    INSERT INTO known_accounts (account, address)
    SELECT ?1, ?2
    WHERE NOT EXISTS (SELECT 1 FROM known_account_tombstones WHERE account = ?1)
    ON CONFLICT DO NOTHING
";

const FORGET_ACCOUNT: &str = "DELETE FROM known_accounts WHERE account = ?1 RETURNING address";

const LAY_ACCOUNT_TOMBSTONE: &str = "
    INSERT INTO known_account_tombstones (account, laid_at) VALUES (?1, ?2)
    ON CONFLICT DO NOTHING
";

const FORGET_OLD_ACCOUNT_TOMBSTONES: &str = "
    DELETE FROM known_account_tombstones WHERE account IN (
        SELECT account FROM known_account_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, account
        LIMIT ?2
    )
";

const ACCOUNT_AT: &str = "
    SELECT MIN(account) FROM known_accounts WHERE address = ?1
    HAVING COUNT(*) = 1
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/sqlite")
}

/// The active blocks, kept in SQLite.
pub struct SqliteBlockCatalog {
    pool: SqlitePool,
}

impl SqliteBlockCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// At most `at_most` active blocks the query finds by the kind and id given,
    /// by their ids, after the one given.
    async fn page(
        &self,
        within: Option<&mut Transaction>,
        query: &'static str,
        (kind, id): (&str, String),
        after: Option<&BlockId>,
        at_most: Option<usize>,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        let found = sqlx::query(query)
            .bind(kind)
            .bind(id)
            .bind(after.map(ToString::to_string))
            .bind(at_most.map_or(-1, |at_most| i64::try_from(at_most).unwrap_or(i64::MAX)))
            .fetch_all(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        found.iter().map(crate::sqlite::summary_in).collect()
    }
}

fn summary_in(row: &SqliteRow) -> Result<BlockSummary, CatalogError> {
    columns::Row {
        block: row.try_get("block").map_err(CatalogError::backend)?,
        blocker_kind: row.try_get("blocker_kind").map_err(CatalogError::backend)?,
        blocker: row.try_get("blocker").map_err(CatalogError::backend)?,
        subject_kind: row.try_get("subject_kind").map_err(CatalogError::backend)?,
        subject: row.try_get("subject").map_err(CatalogError::backend)?,
        blocked_from: row.try_get("blocked_from").map_err(CatalogError::backend)?,
    }
    .summary()
}

#[async_trait]
impl BlockCatalog for SqliteBlockCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &BlockSummary,
    ) -> Result<(), CatalogError> {
        let (blocker_kind, blocker) = columns::blocker(&summary.by);
        let (subject_kind, subject) = columns::subject(&summary.subject);
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(blocker_kind)
            .bind(blocker)
            .bind(subject_kind)
            .bind(subject)
            .bind(columns::from(summary.from))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET)
            .bind(block.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn remember_lifted(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_LIFTED)
            .bind(block.to_string())
            .bind(clock::text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_lifted(
        &self,
        transaction: &mut Transaction,
        block: &BlockId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_LIFTED)
            .bind(block.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn lifted_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<BlockId>, CatalogError> {
        let due: Vec<String> = sqlx::query_scalar(LIFTED_BEFORE)
            .bind(clock::text::to_text(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        due.iter()
            .map(|block| {
                block
                    .parse()
                    .map_err(|_| crate::columns::unreadable("block", block))
            })
            .collect()
    }

    async fn of(
        &self,
        within: Option<&mut Transaction>,
        by: &BlockedBy,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        self.page(within, OF, columns::blocker(by), None, None)
            .await
    }

    async fn of_after(
        &self,
        by: &BlockedBy,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        self.page(None, OF, columns::blocker(by), after, Some(at_most))
            .await
    }

    async fn against_after(
        &self,
        subject: &BlockedSubject,
        after: Option<&BlockId>,
        at_most: usize,
    ) -> Result<Vec<BlockSummary>, CatalogError> {
        self.page(
            None,
            AGAINST,
            columns::subject(subject),
            after,
            Some(at_most),
        )
        .await
    }
}

/// Each account's address, by its digest, kept in a table.
pub struct SqliteKnownAccounts {
    pool: SqlitePool,
}

impl SqliteKnownAccounts {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl KnownAccounts for SqliteKnownAccounts {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        address: &AddressDigest,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_ACCOUNT)
            .bind(account.as_str())
            .bind(address.as_str())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        at: OffsetDateTime,
    ) -> Result<Option<AddressDigest>, CatalogError> {
        let forgotten: Option<String> = sqlx::query_scalar(FORGET_ACCOUNT)
            .bind(account.as_str())
            .fetch_optional(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(LAY_ACCOUNT_TOMBSTONE)
            .bind(account.as_str())
            .bind(clock::text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(forgotten.map(AddressDigest::kept))
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_ACCOUNT_TOMBSTONES)
            .bind(clock::text::to_text(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn account_at(
        &self,
        within: Option<&mut Transaction>,
        address: &AddressDigest,
    ) -> Result<Option<AccountId>, CatalogError> {
        let found: Option<String> = sqlx::query_scalar(ACCOUNT_AT)
            .bind(address.as_str())
            .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(found.map(AccountId::from))
    }
}
