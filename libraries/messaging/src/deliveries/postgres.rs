use async_trait::async_trait;
use serde_json::Value;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::delivering::{CLAIM_FOR, Claim, Deliveries, DeliveryError, Queued};
use crate::listening::{ListenerName, Wakes, Woken};
use crate::message::{Conversation, Message, MessageId};
use crate::routing::RoutingKey;

const LEDGER: &str = "_sqlx_migrations_deliveries";

const ENQUEUE_ALL: &str = "
    INSERT INTO deliveries
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, due_at)
    SELECT listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, occurred_at
    FROM UNNEST($1::text[], $2::uuid[], $3::uuid[], $4::uuid[], $5::text[], $6::jsonb[], $7::bigint[])
        WITH ORDINALITY
        AS batch (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, place)
    ORDER BY place
    ON CONFLICT (listener, message_id) DO NOTHING
";

const CLAIM_DUE: &str = "
    WITH due AS (
        SELECT delivery
        FROM deliveries
        WHERE listener = $5 AND due_at <= $1 AND (claimed_until IS NULL OR claimed_until < $1)
        ORDER BY delivery
        LIMIT $3
        FOR UPDATE SKIP LOCKED
    )
    UPDATE deliveries
    SET claimed_until = $2, claim = $4
    WHERE delivery IN (SELECT delivery FROM due)
    RETURNING delivery, listener, message_id, conversation, caused_by, routing_key, payload,
              occurred_at, attempts
";

const HANDLED: &str = "DELETE FROM deliveries WHERE delivery = $1 AND claim = $2";

const REFUSED: &str = "
    UPDATE deliveries
    SET attempts = attempts + 1, due_at = $2, claimed_until = NULL, claim = NULL,
        last_refusal = $3
    WHERE delivery = $1 AND claim = $4
";

const WAITING: &str = "SELECT count(*) FROM deliveries";

const CHANNEL: &str = "deliveries_waiting_";

const NOTIFY_EACH: &str = "
    SELECT pg_notify(left('deliveries_waiting_' || current_schema(), 63), listener)
    FROM UNNEST($1::text[]) AS listener
";

struct Waking(crate::notifying::Listening);

#[async_trait]
impl Wakes for Waking {
    async fn woken(&mut self) -> Woken {
        self.0
            .told()
            .await
            .and_then(|told| ListenerName::parse(&told).ok())
            .map_or(Woken::Everyone, Woken::For)
    }
}

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

pub struct PostgresDeliveries {
    pool: PgPool,
}

impl PostgresDeliveries {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn unreachable(failure: impl std::error::Error) -> DeliveryError {
    DeliveryError::Unreachable(failure.to_string())
}

fn unreadable(delivery: i64, why: impl std::fmt::Display) -> DeliveryError {
    DeliveryError::Unreadable {
        delivery,
        why: why.to_string(),
    }
}

fn message_in(row: &PgRow, delivery: i64) -> Result<(ListenerName, Message, i32), DeliveryError> {
    let listener: String = row.try_get("listener").map_err(unreachable)?;
    let id: Uuid = row.try_get("message_id").map_err(unreachable)?;
    let conversation: Uuid = row.try_get("conversation").map_err(unreachable)?;
    let caused_by: Option<Uuid> = row.try_get("caused_by").map_err(unreachable)?;
    let routing: String = row.try_get("routing_key").map_err(unreachable)?;
    let payload: Value = row.try_get("payload").map_err(unreachable)?;
    let occurred_at: i64 = row.try_get("occurred_at").map_err(unreachable)?;
    let attempts: i32 = row.try_get("attempts").map_err(unreachable)?;

    Ok((
        ListenerName::parse(&listener).map_err(|why| unreadable(delivery, why))?,
        Message {
            id: MessageId::of(id),
            routing: RoutingKey::parse(&routing).map_err(|why| unreadable(delivery, why))?,
            conversation: Conversation::begun_by(MessageId::of(conversation)),
            caused_by: caused_by.map(MessageId::of),
            occurred_at: clock::from_microseconds(occurred_at)
                .ok_or_else(|| unreadable(delivery, format!("occurred_at: {occurred_at}")))?,
            payload,
        },
        attempts,
    ))
}

impl PostgresDeliveries {
    async fn enqueued_together(
        &self,
        deliveries: &[(ListenerName, Message)],
    ) -> Result<(), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        crate::deliveries::postgres::enqueued_within(&mut transaction, deliveries).await?;

        transaction.commit().await
    }

    async fn gave_up_together(
        &self,
        queued: &Queued,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        let gone = sqlx::query(HANDLED)
            .bind(queued.id)
            .bind(queued.claim.as_uuid())
            .execute(&mut *transaction)
            .await?;
        if gone.rows_affected() == 0 {
            return Ok(());
        }
        if !announced.is_empty() {
            crate::deliveries::postgres::enqueued_within(&mut transaction, announced).await?;
        }

        transaction.commit().await
    }
}

async fn enqueued_within(
    transaction: &mut sqlx::PgConnection,
    deliveries: &[(ListenerName, Message)],
) -> Result<(), sqlx::Error> {
    sqlx::query(ENQUEUE_ALL)
        .bind(column(deliveries, |(listener, _)| {
            listener.as_str().to_owned()
        }))
        .bind(column(deliveries, |(_, message)| message.id.as_uuid()))
        .bind(column(deliveries, |(_, message)| {
            message.conversation.as_message_id().as_uuid()
        }))
        .bind(column(deliveries, |(_, message)| {
            message.caused_by.map(|caused| caused.as_uuid())
        }))
        .bind(column(deliveries, |(_, message)| {
            message.routing.to_string()
        }))
        .bind(column(deliveries, |(_, message)| message.payload.clone()))
        .bind(column(deliveries, |(_, message)| {
            clock::in_microseconds(message.occurred_at)
        }))
        .execute(&mut *transaction)
        .await?;
    let waiting: Vec<String> = crate::delivering::waiting_listeners(deliveries)
        .into_iter()
        .map(|listener| listener.as_str().to_owned())
        .collect();
    sqlx::query(NOTIFY_EACH)
        .bind(waiting)
        .execute(&mut *transaction)
        .await?;

    Ok(())
}

/// One field of every delivery in a batch, as one array the batch is inserted from.
fn column<T>(
    deliveries: &[(ListenerName, Message)],
    field: impl Fn(&(ListenerName, Message)) -> T,
) -> Vec<T> {
    deliveries.iter().map(field).collect()
}

#[async_trait]
impl Deliveries for PostgresDeliveries {
    async fn enqueue(
        &self,
        listener: &ListenerName,
        message: &Message,
    ) -> Result<(), DeliveryError> {
        self.enqueue_all(&[(listener.clone(), message.clone())])
            .await
    }

    async fn enqueue_all(
        &self,
        deliveries: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        if deliveries.is_empty() {
            return Ok(());
        }

        transactions::postgres::retried(|| self.enqueued_together(deliveries))
            .await
            .map_err(unreachable)
    }

    async fn claim_due(
        &self,
        listener: &ListenerName,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<Vec<Queued>, DeliveryError> {
        let claim = Claim::drawn();
        let claimed = transactions::postgres::retried(|| {
            sqlx::query(CLAIM_DUE)
                .bind(clock::in_microseconds(now))
                .bind(clock::in_microseconds(now + CLAIM_FOR))
                .bind(at_most)
                .bind(claim.as_uuid())
                .bind(listener.as_str())
                .fetch_all(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        let mut queued = claimed
            .iter()
            .map(|row| {
                let id: i64 = row.try_get("delivery").map_err(unreachable)?;
                let (listener, message, attempts) = message_in(row, id)?;

                Ok(Queued {
                    id,
                    claim,
                    listener,
                    message,
                    attempts,
                })
            })
            .collect::<Result<Vec<_>, DeliveryError>>()?;
        queued.sort_by_key(|delivery| delivery.id);

        Ok(queued)
    }

    async fn mark_as_handled(&self, queued: &Queued) -> Result<(), DeliveryError> {
        transactions::postgres::retried(|| {
            sqlx::query(HANDLED)
                .bind(queued.id)
                .bind(queued.claim.as_uuid())
                .execute(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        Ok(())
    }

    async fn mark_as_refused(
        &self,
        queued: &Queued,
        why: &str,
        again_at: OffsetDateTime,
    ) -> Result<(), DeliveryError> {
        transactions::postgres::retried(|| {
            sqlx::query(REFUSED)
                .bind(queued.id)
                .bind(clock::in_microseconds(again_at))
                .bind(why)
                .bind(queued.claim.as_uuid())
                .execute(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        Ok(())
    }

    async fn give_up(
        &self,
        queued: &Queued,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        transactions::postgres::retried(|| self.gave_up_together(queued, announced))
            .await
            .map_err(unreachable)
    }

    async fn waiting(&self) -> Result<usize, DeliveryError> {
        let held: i64 = sqlx::query_scalar(WAITING)
            .fetch_one(&self.pool)
            .await
            .map_err(unreachable)?;

        Ok(held as usize)
    }

    async fn wakes(&self) -> Result<Box<dyn Wakes>, DeliveryError> {
        let listening = crate::notifying::listening_to(&self.pool, CHANNEL)
            .await
            .map_err(unreachable)?;

        Ok(Box::new(Waking(listening)))
    }
}
