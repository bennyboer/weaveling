use accounts_core::{
    EmailAddress, InvitationScope, InvitationTicket, InvitationTickets, SecretsError, TokenDigest,
};
use async_trait::async_trait;
use clock::text;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use time::OffsetDateTime;
use transacting::Transaction;
use transacting::sqlite;

use super::SqliteSecrets;

const KEEP_TICKET: &str = "
    INSERT INTO account_invitation_tickets (digest, invitation, email, until, project, by_an_operator)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6)
    ON CONFLICT DO NOTHING
";

const FIND_TICKET: &str = "
    SELECT invitation, email, until, project, by_an_operator
    FROM account_invitation_tickets
    WHERE digest = ?1 AND NOT ended
";

const TAKE_TICKET: &str = "
    UPDATE account_invitation_tickets
    SET ended = TRUE
    WHERE digest = ?1 AND NOT ended
    RETURNING invitation, email, until, project, by_an_operator
";

const DIGEST_OF_TICKET: &str =
    "SELECT digest FROM account_invitation_tickets WHERE invitation = ?1 AND NOT ended";

const RETIRE_TICKET: &str = "
    INSERT INTO account_invitation_tickets (invitation, ended, retired_at)
    VALUES (?1, TRUE, ?2)
    ON CONFLICT (invitation) DO UPDATE
    SET digest = NULL, email = NULL, until = NULL, project = NULL, by_an_operator = FALSE,
        ended = TRUE,
        retired_at = COALESCE(account_invitation_tickets.retired_at, excluded.retired_at)
";

const FORGET_OLD_RETIRED_TICKETS: &str = "
    DELETE FROM account_invitation_tickets WHERE invitation IN (
        SELECT invitation FROM account_invitation_tickets
        WHERE retired_at < ?1
        ORDER BY retired_at, invitation
        LIMIT ?2
    )
";

const FORGET_TICKET: &str = "
    INSERT INTO account_invitation_tickets (invitation, ended)
    VALUES (?1, TRUE)
    ON CONFLICT (invitation) DO UPDATE
    SET ended = TRUE
";

fn to_ticket(row: &SqliteRow) -> Result<InvitationTicket, SecretsError> {
    let email: String = row.try_get("email").map_err(SecretsError::backend)?;
    let until: String = row.try_get("until").map_err(SecretsError::backend)?;
    let until = text::read(&until).ok_or_else(|| {
        SecretsError::Backend(format!("until holds {until:?}, which is no time").into())
    })?;

    Ok(InvitationTicket {
        invitation: row.try_get("invitation").map_err(SecretsError::backend)?,
        to: EmailAddress::new(&email).map_err(SecretsError::backend)?,
        until,
        scope: match row.try_get("project").map_err(SecretsError::backend)? {
            None => InvitationScope::Instance,
            Some(project) => InvitationScope::Project { project },
        },
        by_an_operator: row
            .try_get("by_an_operator")
            .map_err(SecretsError::backend)?,
    })
}

#[async_trait]
impl InvitationTickets for SqliteSecrets {
    async fn keep_ticket(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        ticket: &InvitationTicket,
    ) -> Result<bool, SecretsError> {
        let done = sqlx::query(KEEP_TICKET)
            .bind(digest.as_str())
            .bind(&ticket.invitation)
            .bind(ticket.to.as_str())
            .bind(text::to_text(ticket.until))
            .bind(match &ticket.scope {
                InvitationScope::Instance => None,
                InvitationScope::Project { project } => Some(project.as_str()),
            })
            .bind(ticket.by_an_operator)
            .execute(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(done.rows_affected() == 1)
    }

    async fn find_ticket(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<InvitationTicket>, SecretsError> {
        sqlx::query(FIND_TICKET)
            .bind(digest.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(SecretsError::backend)?
            .as_ref()
            .map(to_ticket)
            .transpose()
    }

    async fn take_ticket(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<Option<InvitationTicket>, SecretsError> {
        sqlx::query(TAKE_TICKET)
            .bind(digest.as_str())
            .fetch_optional(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?
            .as_ref()
            .map(to_ticket)
            .transpose()
    }

    async fn digest_of_ticket(
        &self,
        invitation: &str,
    ) -> Result<Option<TokenDigest>, SecretsError> {
        let found: Option<String> = sqlx::query_scalar(DIGEST_OF_TICKET)
            .bind(invitation)
            .fetch_optional(&self.pool)
            .await
            .map_err(SecretsError::backend)?;

        Ok(found.map(TokenDigest::kept))
    }

    async fn forget_ticket(
        &self,
        transaction: &mut Transaction,
        invitation: &str,
    ) -> Result<(), SecretsError> {
        sqlx::query(FORGET_TICKET)
            .bind(invitation)
            .execute(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn retire_ticket(
        &self,
        transaction: &mut Transaction,
        invitation: &str,
        at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        sqlx::query(RETIRE_TICKET)
            .bind(invitation)
            .bind(text::to_text(at))
            .execute(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?;

        Ok(())
    }

    async fn forget_tombstones_of_tickets_retired_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        Ok(sqlx::query(FORGET_OLD_RETIRED_TICKETS)
            .bind(text::to_text(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(SecretsError::backend)?)
            .await
            .map_err(SecretsError::backend)?
            .rows_affected())
    }
}
