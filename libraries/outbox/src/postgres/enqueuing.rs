use messaging::Message;
use transactions::Transaction;

use crate::outbox::{Origin, OutboxError};
use crate::postgres;

const NOTIFY: &str = "SELECT pg_notify(left('outbox_waiting_' || current_schema(), 63), '')";

const ENQUEUE: &str = "
    INSERT INTO outbox
        (aggregate, kind, version, message_id, conversation, caused_by,
         routing_key, payload, occurred_at)
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
";

const FORGET_PUBLISHED_STATES: &str = "
    DELETE FROM outbox
    WHERE aggregate = $1 AND kind = $2 AND routing_key = $3 AND published_at IS NOT NULL
";

const FORGET_PUBLISHED: &str =
    "DELETE FROM outbox WHERE aggregate = $1 AND kind = $2 AND published_at IS NOT NULL";

/// Forgets the messages of an aggregate that are already published.
/// Messages that still wait are sent as before.
pub async fn forget_published(
    transaction: &mut Transaction,
    aggregate: &str,
    kind: &str,
) -> Result<(), OutboxError> {
    sqlx::query(FORGET_PUBLISHED)
        .bind(aggregate)
        .bind(kind)
        .execute(transactions::postgres::connection(transaction)?)
        .await
        .map_err(unreachable)?;

    Ok(())
}

/// What `Outbox::enqueue_within` does on PostgreSQL, for a store in the same database that holds no outbox.
pub async fn enqueue(
    transaction: &mut Transaction,
    origin: Origin<'_>,
    message: &Message,
) -> Result<(), OutboxError> {
    let connection = transactions::postgres::connection(transaction)?;
    if message.routing.carries_a_state() {
        sqlx::query(FORGET_PUBLISHED_STATES)
            .bind(origin.aggregate)
            .bind(origin.kind)
            .bind(message.routing.to_string())
            .execute(&mut *connection)
            .await
            .map_err(unreachable)?;
    }
    sqlx::query(ENQUEUE)
        .bind(origin.aggregate)
        .bind(origin.kind)
        .bind(origin.version.map(postgres::as_bigint))
        .bind(message.id.as_uuid())
        .bind(message.conversation.as_message_id().as_uuid())
        .bind(message.caused_by.map(|caused| caused.as_uuid()))
        .bind(message.routing.to_string())
        .bind(&message.payload)
        .bind(clock::in_microseconds(message.occurred_at))
        .execute(&mut *connection)
        .await
        .map_err(unreachable)?;

    sqlx::query(NOTIFY)
        .execute(&mut *connection)
        .await
        .map_err(unreachable)?;

    Ok(())
}

fn unreachable(failure: sqlx::Error) -> OutboxError {
    OutboxError::Unreachable(failure.to_string())
}
