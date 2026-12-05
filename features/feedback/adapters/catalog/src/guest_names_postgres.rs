use std::collections::HashMap;

use async_trait::async_trait;
use eventsourcing::GuestId;
use feedback_core::{CatalogError, GuestNameCatalog};
use sqlx::{PgPool, Row};
use transacting::Transaction;
use transacting::postgres::connection;

use crate::postgres::unreachable;

const NAMED: &str = "
    INSERT INTO guest_names (guest, name, version) VALUES ($1, $2, $3)
    ON CONFLICT (guest) DO UPDATE
    SET name = excluded.name, version = excluded.version
    WHERE guest_names.version < excluded.version
";

const NAMES_OF: &str = "
    SELECT guest, name FROM guest_names
    WHERE guest = ANY($1)
";

/// The names guests go by, kept beside the feedback.
pub struct PostgresGuestNameCatalog {
    pool: PgPool,
}

impl PostgresGuestNameCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GuestNameCatalog for PostgresGuestNameCatalog {
    async fn named(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(NAMED)
            .bind(guest.as_str())
            .bind(name)
            .bind(i64::try_from(version).map_err(unreachable)?)
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn names_of(&self, guests: &[GuestId]) -> Result<HashMap<GuestId, String>, CatalogError> {
        let asked: Vec<&str> = guests.iter().map(GuestId::as_str).collect();

        sqlx::query(NAMES_OF)
            .bind(asked)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(|row| {
                let guest: String = row.try_get("guest").map_err(unreachable)?;
                let name: String = row.try_get("name").map_err(unreachable)?;

                Ok((GuestId::from(guest), name))
            })
            .collect()
    }
}
