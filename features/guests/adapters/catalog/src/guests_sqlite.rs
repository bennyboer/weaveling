use async_trait::async_trait;
use clock::text;
use email::EmailAddress;
use eventsourcing::Version;
use guests_core::{
    AccessTokenDigest, CatalogError, GuestCatalog, GuestId, GuestInvitationId, GuestName,
    GuestSummary, ProjectLink, Purpose,
};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use transacting::Transaction;
use transacting::sqlite::connection;

use crate::kept;
use crate::kept::{unreachable, unreadable};

const REMEMBER: &str = "
    INSERT INTO guests (
        guest, version, invitation, subject_kind, subject_id, project, name, email, through,
        access_token, joined_at
    )
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
    ON CONFLICT (guest) DO UPDATE
    SET version = excluded.version,
        name    = excluded.name
    WHERE guests.version < excluded.version
";

const WITH_ACCESS_TOKEN: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, name, email, through,
           access_token, joined_at
    FROM guests
    WHERE access_token = ?1
";

const JOINED_WITH: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, name, email, through,
           access_token, joined_at
    FROM guests
    WHERE invitation = ?1 AND email = ?2
    ORDER BY joined_at DESC, guest DESC
    LIMIT 1
";

/// The guests who joined, on SQLite.
pub struct SqliteGuestCatalog {
    pool: SqlitePool,
}

impl SqliteGuestCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn summary_of(row: &SqliteRow) -> Result<GuestSummary, CatalogError> {
    let id: String = row.try_get("guest").map_err(unreachable)?;
    let version: i64 = row.try_get("version").map_err(unreachable)?;
    let invitation: String = row.try_get("invitation").map_err(unreachable)?;
    let kind: String = row.try_get("subject_kind").map_err(unreachable)?;
    let subject: String = row.try_get("subject_id").map_err(unreachable)?;
    let project: String = row.try_get("project").map_err(unreachable)?;
    let email: Option<String> = row.try_get("email").map_err(unreachable)?;
    let joined_at: String = row.try_get("joined_at").map_err(unreachable)?;

    Ok(GuestSummary {
        id: id
            .parse::<GuestId>()
            .map_err(|_| unreadable(format!("{id:?} is no guest")))?,
        version: Version::of(u64::try_from(version).map_err(unreachable)?),
        invitation: invitation
            .parse::<GuestInvitationId>()
            .map_err(|_| unreadable(format!("{invitation:?} is no invitation")))?,
        subject: kept::subject_read(&kind, &subject)?,
        project: ProjectLink::from(project.as_str()),
        name: GuestName::kept(row.try_get("name").map_err(unreachable)?),
        email: email
            .as_deref()
            .map(EmailAddress::new)
            .transpose()
            .map_err(|_| unreadable("a guest's address is no address".to_owned()))?,
        through: Purpose::kept(row.try_get("through").map_err(unreachable)?),
        access_token: AccessTokenDigest::kept(row.try_get("access_token").map_err(unreachable)?),
        joined_at: text::read(&joined_at)
            .ok_or_else(|| unreadable(format!("{joined_at:?} is no moment")))?,
    })
}

#[async_trait]
impl GuestCatalog for SqliteGuestCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestSummary,
    ) -> Result<(), CatalogError> {
        let (kind, subject) = kept::subject_columns(&summary.subject);
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(unreachable)?)
            .bind(summary.invitation.to_string())
            .bind(kind)
            .bind(subject)
            .bind(summary.project.as_str())
            .bind(summary.name.as_str())
            .bind(summary.email.as_ref().map(EmailAddress::as_str))
            .bind(summary.through.as_str())
            .bind(summary.access_token.as_str())
            .bind(text::written(summary.joined_at))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn with_access_token(
        &self,
        digest: &AccessTokenDigest,
    ) -> Result<Option<GuestSummary>, CatalogError> {
        sqlx::query(WITH_ACCESS_TOKEN)
            .bind(digest.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?
            .as_ref()
            .map(summary_of)
            .transpose()
    }

    async fn joined_with(
        &self,
        invitation: &GuestInvitationId,
        email: &EmailAddress,
    ) -> Result<Option<GuestSummary>, CatalogError> {
        sqlx::query(JOINED_WITH)
            .bind(invitation.to_string())
            .bind(email.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(unreachable)?
            .as_ref()
            .map(summary_of)
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::SqliteFixture;
    use transacting::{SqliteTransactions, Transactions};

    use super::SqliteGuestCatalog;
    use crate::guests_suite::Workbench;
    use crate::sqlite;

    struct OnSqlite {
        fixture: SqliteFixture,
        transactions: SqliteTransactions,
        catalog: SqliteGuestCatalog,
    }

    #[async_trait]
    impl Workbench for OnSqlite {
        type Catalog = SqliteGuestCatalog;

        async fn setup() -> Self {
            let fixture = SqliteFixture::setup();
            let pool = fixture.create_database("guests").await;
            sqlite::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty file");

            Self {
                fixture,
                transactions: SqliteTransactions::new(pool.clone()),
                catalog: SqliteGuestCatalog::new(pool),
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

    crate::guests_suite::guests_conformance_tests!(OnSqlite);
}
