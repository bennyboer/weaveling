use async_trait::async_trait;
use clock::text;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    AccessTokenDigest, CatalogError, GuestCatalog, GuestId, GuestInvitationId, GuestName,
    GuestSummary, Joiner, KnownAs, ProjectLink, Subject,
};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite::connection;

use crate::kept;
use crate::kept::{unreachable, unreadable};

const REMEMBER: &str = "
    INSERT INTO guests (
        guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
        email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    )
    SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16
    WHERE NOT EXISTS (
        SELECT 1 FROM guest_tombstones WHERE guest = ?1 AND laid_at > ?12
    )
    ON CONFLICT (guest) DO UPDATE
    SET version      = excluded.version,
        name         = excluded.name,
        access_token = excluded.access_token,
        shut_out_at  = excluded.shut_out_at,
        shut_out_settled = excluded.shut_out_settled
    WHERE guests.version < excluded.version
";

const WITH_ACCESS_TOKEN: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE access_token = ?1
";

const JOINED_WITH: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE invitation = ?1 AND email = ?2
    ORDER BY joined_at DESC, guest DESC
    LIMIT 1
";

const JOINED_BY: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE account = ?1
    ORDER BY joined_at DESC, guest DESC
";

const GUESTS_ON: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE subject_kind = ?1 AND subject_id = ?2
    ORDER BY joined_at, guest
";

const GUESTS_KNOWN_BY_ACCOUNT: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE project = ?1 AND account = ?2
    ORDER BY joined_at, guest
";

const GUESTS_KNOWN_BY_ADDRESS: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE project = ?1 AND email = ?2
    ORDER BY joined_at, guest
";

const JOINED_THROUGH: &str = "SELECT guest FROM guests WHERE invitation = ?1 ORDER BY guest";

const FORGET_GUEST: &str = "DELETE FROM guests WHERE guest = ?1";

const LAY_GUEST_TOMBSTONE: &str = "
    INSERT INTO guest_tombstones (guest, laid_at) VALUES (?1, ?2)
    ON CONFLICT (guest) DO UPDATE SET laid_at = excluded.laid_at
";

const FORGET_OLD_GUEST_TOMBSTONES: &str = "
    DELETE FROM guest_tombstones WHERE guest IN (
        SELECT guest FROM guest_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, guest
        LIMIT ?2
    )
";

const SHUT_OUT_UNSETTLED_BEFORE: &str = "
    SELECT guest FROM guests
    WHERE shut_out_at < ?1 AND NOT shut_out_settled
    ORDER BY shut_out_at, guest
    LIMIT ?2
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
    let joined_at: String = row.try_get("joined_at").map_err(unreachable)?;
    let shut_out_at: Option<String> = row.try_get("shut_out_at").map_err(unreachable)?;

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
        through: kept::through_read(
            row.try_get::<String, _>("through_meant")
                .map_err(unreachable)?
                .as_str(),
            row.try_get("through_purpose").map_err(unreachable)?,
            row.try_get("through_email").map_err(unreachable)?,
        )?,
        who: joiner_of(row)?,
        joined_at: text::read(&joined_at)
            .ok_or_else(|| unreadable(format!("{joined_at:?} is no moment")))?,
        shut_out_at: shut_out_at
            .as_deref()
            .map(|at| text::read(at).ok_or_else(|| unreadable(format!("{at:?} is no moment"))))
            .transpose()?,
        shut_out_settled: row.try_get("shut_out_settled").map_err(unreachable)?,
    })
}

/// Who joined, as a row keeps it: an account, or a name with the digest of an access token and perhaps an address.
fn joiner_of(row: &SqliteRow) -> Result<Joiner, CatalogError> {
    let account: Option<String> = row.try_get("account").map_err(unreachable)?;
    if let Some(account) = account {
        return Ok(Joiner::Account(AccountId::from(account.as_str())));
    }
    let name: Option<String> = row.try_get("name").map_err(unreachable)?;
    let email: Option<String> = row.try_get("email").map_err(unreachable)?;
    let access_token: Option<String> = row.try_get("access_token").map_err(unreachable)?;

    Ok(Joiner::Named {
        name: GuestName::kept(
            name.ok_or_else(|| unreadable("a guest without an account has no name".to_owned()))?,
        ),
        email: email
            .as_deref()
            .map(EmailAddress::new)
            .transpose()
            .map_err(|_| unreadable("a guest's address is no address".to_owned()))?,
        access_token: AccessTokenDigest::kept(access_token.ok_or_else(|| {
            unreadable("a guest without an account has no access token".to_owned())
        })?),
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
        let through = kept::through_columns(&summary.through);
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(unreachable)?)
            .bind(summary.invitation.to_string())
            .bind(kind)
            .bind(subject)
            .bind(summary.project.as_str())
            .bind(through.purpose)
            .bind(summary.who.account().map(ToString::to_string))
            .bind(summary.who.name().map(GuestName::as_str))
            .bind(summary.who.email().map(EmailAddress::as_str))
            .bind(summary.who.access_token().map(AccessTokenDigest::as_str))
            .bind(text::written(summary.joined_at))
            .bind(summary.shut_out_at.map(text::written))
            .bind(summary.shut_out_settled)
            .bind(through.meant)
            .bind(through.email)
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

    async fn joined_through(
        &self,
        invitation: &GuestInvitationId,
    ) -> Result<Vec<GuestId>, CatalogError> {
        sqlx::query_scalar::<_, String>(JOINED_THROUGH)
            .bind(invitation.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(|guest| {
                guest
                    .parse::<GuestId>()
                    .map_err(|_| unreadable(format!("{guest:?} is no guest")))
            })
            .collect()
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let connection = connection(transaction).map_err(unreachable)?;
        sqlx::query(FORGET_GUEST)
            .bind(guest.to_string())
            .execute(&mut *connection)
            .await
            .map_err(unreachable)?;
        sqlx::query(LAY_GUEST_TOMBSTONE)
            .bind(guest.to_string())
            .bind(text::written(at))
            .execute(&mut *connection)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_GUEST_TOMBSTONES)
            .bind(text::written(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(connection(transaction).map_err(unreachable)?)
            .await
            .map_err(unreachable)?
            .rows_affected())
    }

    async fn shut_out_unsettled_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        sqlx::query_scalar::<_, String>(SHUT_OUT_UNSETTLED_BEFORE)
            .bind(text::written(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(|guest| {
                guest
                    .parse::<GuestId>()
                    .map_err(|_| unreadable(format!("{guest:?} is no guest")))
            })
            .collect()
    }

    async fn guests_on(&self, subject: &Subject) -> Result<Vec<GuestSummary>, CatalogError> {
        let (kind, id) = kept::subject_columns(subject);
        sqlx::query(GUESTS_ON)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(summary_of)
            .collect()
    }

    async fn guests_known_as(
        &self,
        project: &ProjectLink,
        who: &KnownAs,
    ) -> Result<Vec<GuestSummary>, CatalogError> {
        let (asked, by) = match who {
            KnownAs::Account(account) => (GUESTS_KNOWN_BY_ACCOUNT, account.as_str()),
            KnownAs::Address(email) => (GUESTS_KNOWN_BY_ADDRESS, email.as_str()),
        };
        sqlx::query(asked)
            .bind(project.as_str())
            .bind(by)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(summary_of)
            .collect()
    }

    async fn joined_by(&self, account: &AccountId) -> Result<Vec<GuestSummary>, CatalogError> {
        sqlx::query(JOINED_BY)
            .bind(account.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?
            .iter()
            .map(summary_of)
            .collect()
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
