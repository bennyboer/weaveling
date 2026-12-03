use async_trait::async_trait;
use eventsourcing::GuestId;
use readings_core::{CatalogError, GuestReaderCatalog, ReadingCopyId};
use sqlx::{PgPool, Row};
use transacting::Transaction;
use transacting::postgres::connection;

use crate::postgres::unreachable;

const LET_READ: &str = "
    INSERT INTO guest_readers (guest, copy) VALUES ($1, $2)
    ON CONFLICT (guest) DO NOTHING
";

const FORGET_READERS_OF: &str = "DELETE FROM guest_readers WHERE copy = $1";

const READABLE_BY: &str = "SELECT copy FROM guest_readers WHERE guest = $1";

/// Which reading copy each guest may read, on PostgreSQL.
pub struct PostgresGuestReaderCatalog {
    pool: PgPool,
}

impl PostgresGuestReaderCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GuestReaderCatalog for PostgresGuestReaderCatalog {
    async fn let_read(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        sqlx::query(LET_READ)
            .bind(guest.as_str())
            .bind(copy.to_string())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn readable_by(&self, guest: &GuestId) -> Result<Option<ReadingCopyId>, CatalogError> {
        let Some(row) = sqlx::query(READABLE_BY)
            .bind(guest.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?
        else {
            return Ok(None);
        };
        let copy: String = row.try_get("copy").map_err(unreachable)?;

        copy.parse::<ReadingCopyId>()
            .map(Some)
            .map_err(|_| CatalogError::Backend(format!("{copy:?} is no reading copy").into()))
    }

    async fn forget_readers_of(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        sqlx::query(FORGET_READERS_OF)
            .bind(copy.to_string())
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }
}
