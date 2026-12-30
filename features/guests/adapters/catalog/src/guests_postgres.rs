use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    AccessTokenDigest, CatalogError, GuestCatalog, GuestId, GuestInvitationId, GuestName,
    GuestSummary, Joiner, ProjectLink, Subject,
};
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tombstones::{PostgresTombstones, Tombstones};
use transactions::Transaction;
use transactions::postgres;

use crate::kept;

const REMEMBER: &str = "
    INSERT INTO guests (
        guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
        email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email,
        last_active_at
    )
    SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $12
    WHERE NOT EXISTS (
        SELECT 1 FROM tombstones WHERE kind = 'guest' AND id = $1 AND laid_at > $12
    )
    ON CONFLICT (guest) DO UPDATE
    SET version      = EXCLUDED.version,
        name         = EXCLUDED.name,
        access_token = EXCLUDED.access_token,
        shut_out_at  = EXCLUDED.shut_out_at,
        shut_out_settled = EXCLUDED.shut_out_settled
    WHERE guests.version <= EXCLUDED.version
";

const WITH_ACCESS_TOKEN: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE access_token = $1
";

const JOINED_WITH: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE invitation = $1 AND email = $2
    ORDER BY joined_at DESC, guest DESC
    LIMIT 1
";

const JOINED_BY: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE account = $1
    ORDER BY joined_at DESC, guest DESC
";

const GUESTS_ON: &str = "
    SELECT guest, version, invitation, subject_kind, subject_id, project, through_purpose, account, name,
           email, access_token, joined_at, shut_out_at, shut_out_settled, through_meant, through_email
    FROM guests
    WHERE subject_kind = $1 AND subject_id = $2
    ORDER BY joined_at, guest
";

const JOINED_THROUGH: &str = "SELECT guest FROM guests WHERE invitation = $1 ORDER BY guest";

const FORGET_GUEST: &str = "DELETE FROM guests WHERE guest = $1";

const MARK_ACTIVE: &str =
    "UPDATE guests SET last_active_at = $2 WHERE guest = $1 AND last_active_at < $2";

const INACTIVE_SINCE: &str = "
    SELECT guest FROM guests
    WHERE account IS NULL AND last_active_at < $1
    ORDER BY last_active_at, guest
    LIMIT $2
";

const SHUT_OUT_UNSETTLED_BEFORE: &str = "
    SELECT guest FROM guests
    WHERE shut_out_at < $1 AND NOT shut_out_settled
    ORDER BY shut_out_at, guest
    LIMIT $2
";

const IDS_AFTER: &str = "SELECT guest FROM guests WHERE guest > $1 ORDER BY guest LIMIT $2";

const COUNT: &str = "SELECT count(*) FROM guests";

/// The guests who joined, on PostgreSQL.
pub struct PostgresGuestCatalog {
    pool: PgPool,
    tombstones: PostgresTombstones,
}

impl PostgresGuestCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self {
            tombstones: PostgresTombstones::new(pool.clone()),
            pool,
        }
    }
}

fn to_summary(row: &PgRow) -> Result<GuestSummary, CatalogError> {
    let id: String = row.try_get("guest").map_err(CatalogError::backend)?;
    let version: i64 = row.try_get("version").map_err(CatalogError::backend)?;
    let invitation: String = row.try_get("invitation").map_err(CatalogError::backend)?;
    let kind: String = row.try_get("subject_kind").map_err(CatalogError::backend)?;
    let subject: String = row.try_get("subject_id").map_err(CatalogError::backend)?;
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;

    Ok(GuestSummary {
        id: id
            .parse::<GuestId>()
            .map_err(|_| kept::unreadable(format!("{id:?} is no guest")))?,
        version: Version::of(u64::try_from(version).map_err(CatalogError::backend)?),
        invitation: invitation
            .parse::<GuestInvitationId>()
            .map_err(|_| kept::unreadable(format!("{invitation:?} is no invitation")))?,
        subject: kept::subjects::to_subject(&kind, &subject)?,
        project: ProjectLink::from(project.as_str()),
        through: kept::guests::to_through(
            row.try_get::<String, _>("through_meant")
                .map_err(CatalogError::backend)?
                .as_str(),
            row.try_get("through_purpose")
                .map_err(CatalogError::backend)?,
            row.try_get("through_email")
                .map_err(CatalogError::backend)?,
        )?,
        who: to_joiner(row)?,
        joined_at: kept::to_moment(row.try_get("joined_at").map_err(CatalogError::backend)?)?,
        shut_out_at: kept::to_optional_moment(
            row.try_get("shut_out_at").map_err(CatalogError::backend)?,
        )?,
        shut_out_settled: row
            .try_get("shut_out_settled")
            .map_err(CatalogError::backend)?,
    })
}

/// Who joined, as a row keeps it: an account, or a name with the digest of an access token and perhaps an address.
fn to_joiner(row: &PgRow) -> Result<Joiner, CatalogError> {
    let account: Option<String> = row.try_get("account").map_err(CatalogError::backend)?;
    if let Some(account) = account {
        return Ok(Joiner::Account(AccountId::from(account.as_str())));
    }
    let name: Option<String> = row.try_get("name").map_err(CatalogError::backend)?;
    let email: Option<String> = row.try_get("email").map_err(CatalogError::backend)?;
    let access_token: Option<String> =
        row.try_get("access_token").map_err(CatalogError::backend)?;

    Ok(Joiner::Named {
        name: GuestName::kept(name.ok_or_else(|| {
            kept::unreadable("a guest without an account has no name".to_owned())
        })?),
        email: email
            .as_deref()
            .map(EmailAddress::new)
            .transpose()
            .map_err(|_| kept::unreadable("a guest's address is no address".to_owned()))?,
        access_token: AccessTokenDigest::kept(access_token.ok_or_else(|| {
            kept::unreadable("a guest without an account has no access token".to_owned())
        })?),
    })
}

#[async_trait]
impl GuestCatalog for PostgresGuestCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestSummary,
    ) -> Result<(), CatalogError> {
        let (kind, subject) = kept::subjects::to_subject_columns(&summary.subject);
        let through = kept::guests::to_through_columns(&summary.through);
        sqlx::query(REMEMBER)
            .bind(summary.id.to_string())
            .bind(i64::try_from(summary.version.count()).map_err(CatalogError::backend)?)
            .bind(summary.invitation.to_string())
            .bind(kind)
            .bind(subject)
            .bind(summary.project.as_str())
            .bind(through.purpose)
            .bind(summary.who.account().map(ToString::to_string))
            .bind(summary.who.name().map(GuestName::as_str))
            .bind(summary.who.email().map(EmailAddress::as_str))
            .bind(summary.who.access_token().map(AccessTokenDigest::as_str))
            .bind(clock::in_microseconds(summary.joined_at))
            .bind(summary.shut_out_at.map(clock::in_microseconds))
            .bind(summary.shut_out_settled)
            .bind(through.meant)
            .bind(through.email)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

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
            .map_err(CatalogError::backend)?
            .as_ref()
            .map(to_summary)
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
            .map_err(CatalogError::backend)?
            .as_ref()
            .map(to_summary)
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
            .map_err(CatalogError::backend)?
            .iter()
            .map(|guest| {
                guest
                    .parse::<GuestId>()
                    .map_err(|_| kept::unreadable(format!("{guest:?} is no guest")))
            })
            .collect()
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let connection = postgres::connection(transaction).map_err(CatalogError::backend)?;
        sqlx::query(FORGET_GUEST)
            .bind(guest.to_string())
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;
        self.tombstones
            .lay_again(
                transaction,
                crate::tombstone_kinds::GUEST,
                &guest.to_string(),
                at,
            )
            .await
            .map_err(CatalogError::backend)
    }

    async fn mark_active(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(MARK_ACTIVE)
            .bind(guest.to_string())
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn inactive_since(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        sqlx::query_scalar::<_, String>(INACTIVE_SINCE)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|guest| {
                guest
                    .parse::<GuestId>()
                    .map_err(|_| kept::unreadable(format!("{guest:?} is no guest")))
            })
            .collect()
    }

    async fn shut_out_unsettled_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        sqlx::query_scalar::<_, String>(SHUT_OUT_UNSETTLED_BEFORE)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|guest| {
                guest
                    .parse::<GuestId>()
                    .map_err(|_| kept::unreadable(format!("{guest:?} is no guest")))
            })
            .collect()
    }

    async fn guests_on(&self, subject: &Subject) -> Result<Vec<GuestSummary>, CatalogError> {
        let (kind, id) = kept::subjects::to_subject_columns(subject);
        sqlx::query(GUESTS_ON)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_summary)
            .collect()
    }

    async fn joined_by(&self, account: &AccountId) -> Result<Vec<GuestSummary>, CatalogError> {
        sqlx::query(JOINED_BY)
            .bind(account.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_summary)
            .collect()
    }

    async fn ids_after(
        &self,
        after: Option<GuestId>,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(i64::try_from(at_most).map_err(CatalogError::backend)?)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|id| id.parse().map_err(CatalogError::backend))
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;
    use tombstones::{PostgresTombstones, Tombstones};
    use transactions::{PostgresTransactions, Transactions};

    use super::PostgresGuestCatalog;
    use crate::guests_suite::Workbench;
    use crate::postgres;

    struct OnPostgres {
        fixture: PostgresFixture,
        transactions: PostgresTransactions,
        catalog: PostgresGuestCatalog,
        tombstones: PostgresTombstones,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Catalog = PostgresGuestCatalog;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool = fixture.create_schema("guests").await;
            tombstones::postgres::migrations()
                .run(&pool)
                .await
                .expect("the tombstones should lay down beside");
            postgres::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                transactions: PostgresTransactions::new(pool.clone()),
                catalog: PostgresGuestCatalog::new(pool.clone()),
                tombstones: PostgresTombstones::new(pool),
            }
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.catalog
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.tombstones
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::guests_suite::guests_conformance_tests!(OnPostgres);
}
