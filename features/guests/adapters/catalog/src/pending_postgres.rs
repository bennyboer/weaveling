use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use guests_core::{
    CatalogError, PasswordDigest, PendingGuestInvitations, PendingInvitation, PendingInvitationId,
    Subject,
};
use speech::Language;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

const KEEP: &str = "
    INSERT INTO pending_guest_invitations
        (pending, subject_kind, subject, asked_by, emails, known, password, language, asked_at)
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
";

const PENDING_ON: &str = "
    SELECT pending, subject_kind, subject, asked_by, emails, known, password, language, asked_at
    FROM pending_guest_invitations
    WHERE subject_kind = $1 AND subject = $2
    ORDER BY asked_at, pending
";

const FORGET: &str = "DELETE FROM pending_guest_invitations WHERE pending = $1";

const FORGET_ASKED_BEFORE: &str = "
    DELETE FROM pending_guest_invitations WHERE pending IN (
        SELECT pending FROM pending_guest_invitations
        WHERE asked_at < $1
        ORDER BY asked_at, pending
        LIMIT $2
    )
";

/// The people invited to subjects not heard of yet, on PostgreSQL.
pub struct PostgresPendingGuestInvitations {
    pool: PgPool,
}

impl PostgresPendingGuestInvitations {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn to_pending(row: &PgRow) -> Result<PendingInvitation, CatalogError> {
    let id: String = row.try_get("pending").map_err(CatalogError::backend)?;
    let subject_kind: String = row.try_get("subject_kind").map_err(CatalogError::backend)?;
    let subject: String = row.try_get("subject").map_err(CatalogError::backend)?;
    let asked_by: String = row.try_get("asked_by").map_err(CatalogError::backend)?;
    let emails: String = row.try_get("emails").map_err(CatalogError::backend)?;
    let known: String = row.try_get("known").map_err(CatalogError::backend)?;
    let password: Option<String> = row.try_get("password").map_err(CatalogError::backend)?;
    let language: String = row.try_get("language").map_err(CatalogError::backend)?;

    Ok(PendingInvitation {
        id: id
            .parse::<PendingInvitationId>()
            .map_err(|_| crate::kept::unreadable(format!("{id:?} is no pending invitation")))?,
        subject: crate::kept::subjects::to_subject(&subject_kind, &subject)?,
        asked_by: AccountId::from(asked_by),
        emails: crate::kept::pending_guest_invitations::to_values(&emails)
            .map(|email| {
                EmailAddress::new(email)
                    .map_err(|_| crate::kept::unreadable(format!("{email:?} is no address")))
            })
            .collect::<Result<_, _>>()?,
        known: crate::kept::pending_guest_invitations::to_values(&known)
            .map(str::to_owned)
            .collect(),
        password: password.map(PasswordDigest::kept),
        language: Language::told(&language)
            .ok_or_else(|| crate::kept::unreadable(format!("{language:?} is no language")))?,
        asked_at: crate::kept::to_moment(row.try_get("asked_at").map_err(CatalogError::backend)?)?,
    })
}

#[async_trait]
impl PendingGuestInvitations for PostgresPendingGuestInvitations {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        pending: &PendingInvitation,
    ) -> Result<(), CatalogError> {
        let (kind, id) = crate::kept::subjects::to_subject_columns(&pending.subject);
        sqlx::query(KEEP)
            .bind(pending.id.to_string())
            .bind(kind)
            .bind(id)
            .bind(pending.asked_by.as_str())
            .bind(crate::kept::pending_guest_invitations::to_lines(
                pending.emails.iter().map(EmailAddress::as_str),
            ))
            .bind(crate::kept::pending_guest_invitations::to_lines(
                pending.known.iter().map(String::as_str),
            ))
            .bind(pending.password.as_ref().map(PasswordDigest::as_str))
            .bind(pending.language.tag())
            .bind(clock::in_microseconds(pending.asked_at))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn pending_on(&self, subject: &Subject) -> Result<Vec<PendingInvitation>, CatalogError> {
        let (kind, id) = crate::kept::subjects::to_subject_columns(subject);
        sqlx::query(PENDING_ON)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(to_pending)
            .collect()
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &PendingInvitationId,
    ) -> Result<bool, CatalogError> {
        Ok(sqlx::query(FORGET)
            .bind(id.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected()
            > 0)
    }

    async fn forget_asked_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_ASKED_BEFORE)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use test_harness::PostgresFixture;
    use transactions::{PostgresTransactions, Transactions};

    use crate::pending_suite::Workbench;
    use crate::postgres;

    use super::*;

    struct OnPostgres {
        fixture: PostgresFixture,
        transactions: PostgresTransactions,
        pending: PostgresPendingGuestInvitations,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Store = PostgresPendingGuestInvitations;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool = fixture.create_schema("guests").await;
            postgres::migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");

            Self {
                fixture,
                transactions: PostgresTransactions::new(pool.clone()),
                pending: PostgresPendingGuestInvitations::new(pool),
            }
        }

        fn store(&self) -> &PostgresPendingGuestInvitations {
            &self.pending
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        async fn cleanup(self) {
            self.fixture.cleanup().await;
        }
    }

    crate::pending_suite::pending_conformance_tests!(OnPostgres);
}
