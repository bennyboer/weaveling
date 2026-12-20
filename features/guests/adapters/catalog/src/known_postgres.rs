use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    CatalogError, GuestName, KnownAs, KnownProjectGuestCatalog, KnownProjectGuestId,
    KnownProjectGuestSummary, ProjectLink,
};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::postgres;

use crate::kept;

const REMEMBER: &str = "
    INSERT INTO known_project_guests (
        known, version, project, account, email, name, subjects, invited_address, with_guests,
        reachable, last_contacted_at
    )
    SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11
    WHERE NOT EXISTS (
        SELECT 1 FROM known_project_guest_tombstones WHERE known = $1 AND laid_at > $11
    )
    ON CONFLICT (known) DO UPDATE
    SET version = excluded.version,
        project = excluded.project,
        account = excluded.account,
        email = excluded.email,
        name = excluded.name,
        subjects = excluded.subjects,
        invited_address = excluded.invited_address,
        with_guests = excluded.with_guests,
        reachable = excluded.reachable,
        last_contacted_at = excluded.last_contacted_at
    WHERE known_project_guests.version < excluded.version
";

const GUESTLESS_CONTACTED_BEFORE: &str = "
    SELECT known FROM known_project_guests
    WHERE with_guests = FALSE AND last_contacted_at < $1
    ORDER BY last_contacted_at, known
    LIMIT $2
";

const FORGET: &str = "DELETE FROM known_project_guests WHERE known = $1";

const LAY_TOMBSTONE: &str = "
    INSERT INTO known_project_guest_tombstones (known, laid_at) VALUES ($1, $2)
    ON CONFLICT (known) DO UPDATE SET laid_at = excluded.laid_at
";

const FORGET_OLD_TOMBSTONES: &str = "
    DELETE FROM known_project_guest_tombstones WHERE known IN (
        SELECT known FROM known_project_guest_tombstones
        WHERE laid_at < $1
        ORDER BY laid_at, known
        LIMIT $2
    )
";

const REACHABLE_IN: &str = "
    SELECT known, version, project, account, email, name, subjects, invited_address, with_guests,
           reachable, last_contacted_at
    FROM known_project_guests
    WHERE project = $1 AND reachable = TRUE
    ORDER BY last_contacted_at, known
";

/// The guests each project knows, on Postgres.
pub struct PostgresKnownProjectGuestCatalog {
    pool: PgPool,
}

impl PostgresKnownProjectGuestCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl KnownProjectGuestCatalog for PostgresKnownProjectGuestCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &KnownProjectGuestSummary,
    ) -> Result<(), CatalogError> {
        let (account, email) = match &summary.who {
            KnownAs::Account(account) => (Some(account.as_str()), None),
            KnownAs::Address(email) => (None, Some(email.as_str())),
        };
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(CatalogError::backend)?)
            .bind(summary.project.as_str())
            .bind(account)
            .bind(email)
            .bind(summary.name.as_ref().map(GuestName::as_str))
            .bind(kept::known_project_guests::to_subjects_column(
                &summary.subjects,
            ))
            .bind(summary.invited_address.as_ref().map(EmailAddress::as_str))
            .bind(summary.with_guests)
            .bind(summary.reachable)
            .bind(summary.last_contacted_at)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let connection = postgres::connection(transaction).map_err(CatalogError::backend)?;
        sqlx::query(FORGET)
            .bind(known.to_string())
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(known.to_string())
            .bind(at)
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_TOMBSTONES)
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn guestless_contacted_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<KnownProjectGuestId>, CatalogError> {
        sqlx::query(GUESTLESS_CONTACTED_BEFORE)
            .bind(before)
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let known: String = row.try_get("known").map_err(CatalogError::backend)?;
                known
                    .parse()
                    .map_err(|_| kept::unreadable(format!("{known:?} is no known guest")))
            })
            .collect()
    }

    async fn reachable_in(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<KnownProjectGuestSummary>, CatalogError> {
        sqlx::query(REACHABLE_IN)
            .bind(project.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let known: String = row.try_get("known").map_err(CatalogError::backend)?;
                let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
                let project: String = row.try_get("project").map_err(CatalogError::backend)?;
                let account: Option<String> =
                    row.try_get("account").map_err(CatalogError::backend)?;
                let email: Option<String> = row.try_get("email").map_err(CatalogError::backend)?;
                let name: Option<String> = row.try_get("name").map_err(CatalogError::backend)?;
                let subjects: String = row.try_get("subjects").map_err(CatalogError::backend)?;
                let invited_address: Option<String> = row
                    .try_get("invited_address")
                    .map_err(CatalogError::backend)?;

                Ok(KnownProjectGuestSummary {
                    id: known
                        .parse()
                        .map_err(|_| kept::unreadable(format!("{known:?} is no known guest")))?,
                    version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
                    project: ProjectLink::from(project.as_str()),
                    who: match (account, email) {
                        (Some(account), _) => KnownAs::Account(AccountId::from(account)),
                        (None, Some(email)) => {
                            KnownAs::Address(EmailAddress::new(&email).map_err(|_| {
                                kept::unreadable(format!("{email:?} is no address"))
                            })?)
                        }
                        (None, None) => {
                            return Err(kept::unreadable(format!(
                                "{known:?} is known by neither an account nor an address"
                            )));
                        }
                    },
                    name: name.map(GuestName::kept),
                    subjects: kept::known_project_guests::to_subjects(&subjects)?,
                    invited_address: invited_address
                        .map(|email| {
                            EmailAddress::new(&email)
                                .map_err(|_| kept::unreadable(format!("{email:?} is no address")))
                        })
                        .transpose()?,
                    with_guests: row.try_get("with_guests").map_err(CatalogError::backend)?,
                    reachable: row.try_get("reachable").map_err(CatalogError::backend)?,
                    last_contacted_at: row
                        .try_get("last_contacted_at")
                        .map_err(CatalogError::backend)?,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;
    use transacting::{PostgresTransactions, Transactions};

    use super::*;
    use crate::known_suite::Workbench;
    use crate::postgres;

    struct OnPostgres {
        fixture: PostgresFixture,
        catalog: PostgresKnownProjectGuestCatalog,
        transactions: PostgresTransactions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Catalog = PostgresKnownProjectGuestCatalog;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool = fixture.create_schema("guests").await;
            postgres::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down");

            Self {
                fixture,
                transactions: PostgresTransactions::new(pool.clone()),
                catalog: PostgresKnownProjectGuestCatalog::new(pool),
            }
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::known_suite::known_conformance_tests!(OnPostgres);
}
