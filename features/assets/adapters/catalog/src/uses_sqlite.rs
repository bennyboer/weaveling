use std::collections::{BTreeSet, HashMap};

use assets_core::{
    AssetId, AssetUse, AssetUses, CatalogError, Holder, LAST_VERSION, Purpose, ReadingCopyLink,
};
use async_trait::async_trait;
use eventsourcing::Version;
use sqlx::{AssertSqlSafe, Row};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

const HOLD: &str = "
    INSERT INTO asset_use_holders (purpose, holder_kind, holder, version, gone_at)
    VALUES (?1, ?2, ?3, ?4, ?5)
    ON CONFLICT (purpose, holder_kind, holder) DO UPDATE
    SET version = excluded.version, gone_at = excluded.gone_at
    WHERE asset_use_holders.version < excluded.version
    RETURNING version
";

const LET_GO: &str =
    "DELETE FROM asset_uses WHERE purpose = ?1 AND holder_kind = ?2 AND holder = ?3";

const USE: &str =
    "INSERT INTO asset_uses (purpose, holder_kind, holder, asset) VALUES (?1, ?2, ?3, ?4)";

const KEEP_READING_COPY: &str = "
    INSERT INTO asset_reading_copies (copy, version, open_until)
    SELECT ?1, ?2, ?3
    WHERE NOT EXISTS (
        SELECT 1 FROM asset_use_holders
        WHERE purpose = ?4 AND holder_kind = ?5 AND holder = ?1 AND version = ?6
    )
    ON CONFLICT (copy) DO UPDATE SET version = excluded.version, open_until = excluded.open_until
    WHERE asset_reading_copies.version <= excluded.version
";

const FORGET_READING_COPY: &str = "DELETE FROM asset_reading_copies WHERE copy = ?1";

const FORGET_OLD: &str = "
    DELETE FROM asset_use_holders WHERE (purpose, holder_kind, holder) IN (
        SELECT purpose, holder_kind, holder FROM asset_use_holders
        WHERE gone_at < ?1
        ORDER BY gone_at, purpose, holder_kind, holder
        LIMIT ?2
    )
";

/// What uses which asset, stored in Sqlite next to the assets.
/// `asset_use_holders` keeps each holder's version and tombstone, `asset_uses` the assets it uses.
#[derive(Debug, Default)]
pub struct SqliteAssetUses;

impl SqliteAssetUses {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl AssetUses for SqliteAssetUses {
    async fn keep_uses(
        &self,
        transaction: &mut Transaction,
        purpose: Purpose,
        by: &Holder,
        assets: &BTreeSet<AssetId>,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let purpose = crate::kept::uses::to_purpose_column(purpose);
        let (holder_kind, holder) = crate::kept::uses::to_holder_columns(by);
        let stored: Option<i64> = sqlx::query_scalar(HOLD)
            .bind(purpose)
            .bind(holder_kind)
            .bind(&holder)
            .bind(crate::kept::to_size_column(version.count())?)
            .bind(assets.is_empty().then(|| clock::text::to_text(at)))
            .fetch_optional(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        if stored.is_none() {
            return Ok(());
        }

        sqlx::query(LET_GO)
            .bind(purpose)
            .bind(holder_kind)
            .bind(&holder)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        for asset in assets {
            sqlx::query(USE)
                .bind(purpose)
                .bind(holder_kind)
                .bind(&holder)
                .bind(asset.to_string())
                .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;
        }

        Ok(())
    }

    async fn uses_of(
        &self,
        transaction: &mut Transaction,
        assets: &[AssetId],
    ) -> Result<Vec<(AssetId, AssetUse)>, CatalogError> {
        if assets.is_empty() {
            return Ok(Vec::new());
        }
        let asked = format!(
            "SELECT asset, purpose, holder_kind, holder FROM asset_uses WHERE asset IN ({})",
            (1..=assets.len())
                .map(|nth| format!("?{nth}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut asking = sqlx::query(AssertSqlSafe(asked));
        for asset in assets {
            asking = asking.bind(asset.to_string());
        }
        let rows = asking
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        rows.iter()
            .map(|row| {
                let asset: String = row.try_get("asset").map_err(CatalogError::backend)?;
                let purpose: String = row.try_get("purpose").map_err(CatalogError::backend)?;
                let holder_kind: String =
                    row.try_get("holder_kind").map_err(CatalogError::backend)?;
                let holder: String = row.try_get("holder").map_err(CatalogError::backend)?;
                Ok((
                    asset.parse().map_err(CatalogError::backend)?,
                    AssetUse {
                        purpose: crate::kept::uses::to_purpose(&purpose)?,
                        by: crate::kept::uses::to_holder(&holder_kind, &holder)?,
                    },
                ))
            })
            .collect()
    }

    async fn keep_reading_copy(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), CatalogError> {
        sqlx::query(KEEP_READING_COPY)
            .bind(copy.to_string())
            .bind(crate::kept::to_size_column(version.count())?)
            .bind(open_until.map(clock::text::to_text))
            .bind(crate::kept::uses::to_purpose_column(
                Purpose::ReadingCopyImage,
            ))
            .bind(crate::kept::uses::to_holder_columns(&Holder::ReadingCopy(copy.clone())).0)
            .bind(crate::kept::to_size_column(LAST_VERSION.count())?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_reading_copy(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_READING_COPY)
            .bind(copy.to_string())
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn open_until_of(
        &self,
        transaction: &mut Transaction,
        copies: &[ReadingCopyLink],
    ) -> Result<HashMap<ReadingCopyLink, Option<OffsetDateTime>>, CatalogError> {
        if copies.is_empty() {
            return Ok(HashMap::new());
        }
        let asked = format!(
            "SELECT copy, open_until FROM asset_reading_copies WHERE copy IN ({})",
            (1..=copies.len())
                .map(|nth| format!("?{nth}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut asking = sqlx::query(AssertSqlSafe(asked));
        for copy in copies {
            asking = asking.bind(copy.to_string());
        }
        let rows = asking
            .fetch_all(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        rows.iter()
            .map(|row| {
                let copy: String = row.try_get("copy").map_err(CatalogError::backend)?;
                let open_until: Option<String> =
                    row.try_get("open_until").map_err(CatalogError::backend)?;
                let open_until = match open_until {
                    Some(written) => Some(clock::text::read(&written).ok_or_else(|| {
                        CatalogError::Backend(format!("no moment is {written}").into())
                    })?),
                    None => None,
                };
                Ok((ReadingCopyLink::from(copy.as_str()), open_until))
            })
            .collect()
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD)
            .bind(clock::text::to_text(before))
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use sqlx::SqlitePool;
    use test_harness::SqliteFixture;
    use transacting::{SqliteTransactions, Transactions};

    use super::*;
    use crate::sqlite;
    use crate::uses_suite::Workbench;

    struct OnSqlite {
        fixture: SqliteFixture,
        store: SqliteAssetUses,
        transactions: SqliteTransactions,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Store = SqliteAssetUses;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool: SqlitePool = fixture.create_database("assets").await;
            sqlite::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                store: SqliteAssetUses::new(),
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

    crate::uses_conformance_tests!(OnSqlite);
}
