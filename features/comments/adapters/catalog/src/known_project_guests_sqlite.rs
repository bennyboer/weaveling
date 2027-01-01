use std::collections::HashSet;

use async_trait::async_trait;
use comments_core::{CatalogError, KnownProjectGuestLink, KnownProjectGuests};
use eventsourcing::GuestId;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use tombstones::{SqliteTombstones, Tombstones};
use transactions::Transaction;
use transactions::sqlite;

const JOINED_OR_LET_GO: &str = "
    INSERT INTO known_project_guest_guests (guest, known, known_since, version, let_go)
    SELECT ?1, ?2, ?3, ?4, ?5
    WHERE NOT EXISTS (
        SELECT 1 FROM tombstones
        WHERE kind = 'known-project-guest' AND id = ?2 AND laid_at >= ?3
    )
    ON CONFLICT (guest) DO UPDATE
    SET known = excluded.known,
        known_since = excluded.known_since,
        version = excluded.version,
        let_go = excluded.let_go
    WHERE (known_project_guest_guests.known_since, known_project_guest_guests.version)
        < (excluded.known_since, excluded.version)
";

const CONSENTS: &str = "
    INSERT INTO known_project_guests (known, mentions_by_mail, known_since, version)
    SELECT ?1, ?2, ?3, ?4
    WHERE NOT EXISTS (
        SELECT 1 FROM tombstones
        WHERE kind = 'known-project-guest' AND id = ?1 AND laid_at >= ?3
    )
    ON CONFLICT (known) DO UPDATE
    SET mentions_by_mail = excluded.mentions_by_mail,
        known_since = excluded.known_since,
        version = excluded.version
    WHERE (known_project_guests.known_since, known_project_guests.version)
        < (excluded.known_since, excluded.version)
";

const FORGET_GUESTS: &str =
    "DELETE FROM known_project_guest_guests WHERE known = ?1 AND known_since <= ?2";

const FORGET_CONSENTS: &str =
    "DELETE FROM known_project_guests WHERE known = ?1 AND known_since <= ?2";

const TOLD_OF_MENTIONS_AMONG: &str = "
    SELECT guests.guest FROM known_project_guest_guests guests
    JOIN known_project_guests known ON known.known = guests.known
    WHERE known.mentions_by_mail AND NOT guests.let_go AND guests.guest IN (SELECT value FROM json_each(?1))
";

/// Whom their project knows the guests as, and whether they consent to be told of mentions by mail,
/// kept beside the comments.
pub struct SqliteKnownProjectGuests {
    pool: SqlitePool,
    tombstones: SqliteTombstones,
}

impl SqliteKnownProjectGuests {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            tombstones: SqliteTombstones::new(pool.clone()),
            pool,
        }
    }
}

/// Keeps a guest as joined or let go of, as told of whom they are known as since a time and at a version,
/// unless something newer was told of the guest.
async fn keep_guest(
    transaction: &mut Transaction,
    known: &KnownProjectGuestLink,
    guest: &GuestId,
    known_since: OffsetDateTime,
    version: u64,
    let_go: bool,
) -> Result<(), CatalogError> {
    sqlx::query(JOINED_OR_LET_GO)
        .bind(guest.as_str())
        .bind(known.as_str())
        .bind(clock::in_microseconds(known_since))
        .bind(i64::try_from(version).map_err(CatalogError::backend)?)
        .bind(let_go)
        .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
        .await
        .map_err(CatalogError::backend)?;

    Ok(())
}

#[async_trait]
impl KnownProjectGuests for SqliteKnownProjectGuests {
    async fn keep_joined_guest(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError> {
        keep_guest(transaction, known, guest, known_since, version, false).await
    }

    async fn keep_consent_to_mentions(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        consents: bool,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError> {
        sqlx::query(CONSENTS)
            .bind(known.as_str())
            .bind(consents)
            .bind(clock::in_microseconds(known_since))
            .bind(i64::try_from(version).map_err(CatalogError::backend)?)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn let_go_of_guest(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError> {
        keep_guest(transaction, known, guest, known_since, version, true).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay_again(
                transaction,
                crate::tombstone_kinds::KNOWN_PROJECT_GUEST,
                known.as_str(),
                at,
            )
            .await
            .map_err(CatalogError::backend)?;
        for forgetting in [FORGET_GUESTS, FORGET_CONSENTS] {
            sqlx::query(forgetting)
                .bind(known.as_str())
                .bind(clock::in_microseconds(at))
                .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;
        }

        Ok(())
    }

    async fn told_of_mentions_among(
        &self,
        guests: &[GuestId],
    ) -> Result<HashSet<GuestId>, CatalogError> {
        let asked: Vec<&str> = guests.iter().map(GuestId::as_str).collect();

        sqlx::query(TOLD_OF_MENTIONS_AMONG)
            .bind(serde_json::to_string(&asked).expect("guests are plain data"))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let guest: String = row.try_get("guest").map_err(CatalogError::backend)?;

                Ok(GuestId::from(guest))
            })
            .collect()
    }
}
