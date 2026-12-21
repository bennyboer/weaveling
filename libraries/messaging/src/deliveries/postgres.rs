use async_trait::async_trait;
use serde_json::Value;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::delivering::{
    CLAIM_FOR, Claim, DeadLetter, DeadLetterFilter, DeadLettersFound, DeadLettersSummary,
    Deliveries, DeliveryError, Queued,
};
use crate::listening::{ListenerName, Wakes, Woken};
use crate::message::{Conversation, Message, MessageId};
use crate::routing::RoutingKey;

const LEDGER: &str = "_sqlx_migrations_deliveries";

const ENQUEUE_ALL: &str = "
    INSERT INTO deliveries
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, due_at)
    SELECT listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, occurred_at
    FROM UNNEST($1::text[], $2::uuid[], $3::uuid[], $4::uuid[], $5::text[], $6::jsonb[], $7::timestamptz[])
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

const GIVE_UP: &str = "
    WITH gone AS (
        DELETE FROM deliveries
        WHERE delivery = $1 AND claim = $4
        RETURNING listener, message_id, conversation, caused_by, routing_key, payload,
                  occurred_at, attempts
    )
    INSERT INTO dead_letters
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at,
         attempts, why, given_up_at)
    SELECT listener, message_id, conversation, caused_by, routing_key, payload, occurred_at,
           attempts + 1, $2, $3
    FROM gone
";

const DEAD_LETTERS: &str = "
    SELECT dead_letter, listener, message_id, conversation, caused_by, routing_key, payload,
           occurred_at, attempts, why, given_up_at, acknowledged_at
    FROM dead_letters
    ORDER BY dead_letter
";

const DEAD_LETTERS_FOUND: &str = "
    SELECT dead_letter, listener, message_id, conversation, caused_by, routing_key, payload,
           occurred_at, attempts, why, given_up_at, acknowledged_at
    FROM dead_letters
    WHERE ($1::text IS NULL OR listener = $1) AND ($2 OR acknowledged_at IS NULL)
    ORDER BY dead_letter DESC
    LIMIT $3
";

const DEAD_LETTERS_COUNTED: &str = "
    SELECT count(*) AS matching, count(*) FILTER (WHERE occurred_at < $3) AS too_old
    FROM dead_letters
    WHERE ($1::text IS NULL OR listener = $1) AND ($2 OR acknowledged_at IS NULL)
";

const REFUSING_LISTENERS: &str = "
    SELECT listener, count(*) AS refused
    FROM dead_letters
    WHERE $1 OR acknowledged_at IS NULL
    GROUP BY listener
    ORDER BY refused DESC, listener
";

const DEAD_LETTERS_SUMMARY: &str = "
    SELECT EXISTS (SELECT 1 FROM dead_letters) AS any,
           (SELECT max(dead_letter) FROM dead_letters WHERE acknowledged_at IS NULL)
               AS newest_not_acknowledged
";

const RETRY_ALL: &str = "
    WITH revived AS (
        DELETE FROM dead_letters
        WHERE ($1::text IS NULL OR listener = $1) AND ($2 OR acknowledged_at IS NULL)
          AND occurred_at >= $3
        RETURNING dead_letter, listener, message_id, conversation, caused_by, routing_key,
                  payload, occurred_at
    )
    INSERT INTO deliveries
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, due_at)
    SELECT listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, $4
    FROM revived
    ORDER BY dead_letter
    ON CONFLICT (listener, message_id) DO NOTHING
";

const RETRY: &str = "
    WITH revived AS (
        DELETE FROM dead_letters
        WHERE dead_letter = $1
        RETURNING listener, message_id, conversation, caused_by, routing_key, payload,
                  occurred_at
    )
    INSERT INTO deliveries
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, due_at)
    SELECT listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, $2
    FROM revived
    ON CONFLICT (listener, message_id) DO NOTHING
";

const ACKNOWLEDGE: &str = "
    UPDATE dead_letters
    SET acknowledged_at = coalesce(acknowledged_at, $2)
    WHERE dead_letter = $1
";

const FORGET_OLD_ACKNOWLEDGED: &str = "
    DELETE FROM dead_letters
    WHERE dead_letter IN (
        SELECT dead_letter FROM dead_letters
        WHERE occurred_at < $1 AND acknowledged_at IS NOT NULL
        ORDER BY dead_letter
        LIMIT $2
    )
";

const FORGET_WHAT_OLD_UNACKNOWLEDGED_TOLD: &str = "
    UPDATE dead_letters
    SET payload = 'null'::jsonb
    WHERE dead_letter IN (
        SELECT dead_letter FROM dead_letters
        WHERE occurred_at < $1 AND acknowledged_at IS NULL AND payload <> 'null'::jsonb
        ORDER BY dead_letter
        LIMIT $2
    )
";

const WAITING: &str = "SELECT count(*) FROM deliveries";

const CHANNEL: &str = "deliveries_waiting_";

const NOTIFY: &str = "SELECT pg_notify(left('deliveries_waiting_' || current_schema(), 63), $1)";

const NOTIFY_EACH: &str = "
    SELECT pg_notify(left('deliveries_waiting_' || current_schema(), 63), listener)
    FROM UNNEST($1::text[]) AS listener
";

const FOR_EVERYONE: &str = "";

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
    let occurred_at: OffsetDateTime = row.try_get("occurred_at").map_err(unreachable)?;
    let attempts: i32 = row.try_get("attempts").map_err(unreachable)?;

    Ok((
        ListenerName::parse(&listener).map_err(|why| unreadable(delivery, why))?,
        Message {
            id: MessageId::of(id),
            routing: RoutingKey::parse(&routing).map_err(|why| unreadable(delivery, why))?,
            conversation: Conversation::begun_by(MessageId::of(conversation)),
            caused_by: caused_by.map(MessageId::of),
            occurred_at,
            payload,
        },
        attempts,
    ))
}

fn dead_letter_in(row: &PgRow) -> Result<DeadLetter, DeliveryError> {
    let id: i64 = row.try_get("dead_letter").map_err(unreachable)?;
    let (listener, message, attempts) = message_in(row, id)?;

    Ok(DeadLetter {
        id,
        listener,
        message,
        attempts,
        why: row.try_get("why").map_err(unreachable)?,
        given_up_at: row.try_get("given_up_at").map_err(unreachable)?,
        acknowledged_at: row.try_get("acknowledged_at").map_err(unreachable)?,
    })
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
        why: &str,
        at: OffsetDateTime,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        let gone = sqlx::query(GIVE_UP)
            .bind(queued.id)
            .bind(why)
            .bind(at)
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
        .bind(column(deliveries, |(_, message)| message.occurred_at))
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

        transacting::postgres::retried(|| self.enqueued_together(deliveries))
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
        let claimed = transacting::postgres::retried(|| {
            sqlx::query(CLAIM_DUE)
                .bind(now)
                .bind(now + CLAIM_FOR)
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
        transacting::postgres::retried(|| {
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
        transacting::postgres::retried(|| {
            sqlx::query(REFUSED)
                .bind(queued.id)
                .bind(again_at)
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
        why: &str,
        at: OffsetDateTime,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        transacting::postgres::retried(|| self.gave_up_together(queued, why, at, announced))
            .await
            .map_err(unreachable)
    }

    async fn dead_letters(&self) -> Result<Vec<DeadLetter>, DeliveryError> {
        let found = sqlx::query(DEAD_LETTERS)
            .fetch_all(&self.pool)
            .await
            .map_err(unreachable)?;

        found.iter().map(dead_letter_in).collect()
    }

    async fn dead_letters_found(
        &self,
        filter: &DeadLetterFilter,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<DeadLettersFound, DeliveryError> {
        let mut connection = self.pool.acquire().await.map_err(unreachable)?;
        let listener = filter.listener.as_ref().map(ListenerName::as_str);

        let letters = sqlx::query(DEAD_LETTERS_FOUND)
            .bind(listener)
            .bind(filter.acknowledged_too)
            .bind(at_most)
            .fetch_all(&mut *connection)
            .await
            .map_err(unreachable)?;
        let counted = sqlx::query(DEAD_LETTERS_COUNTED)
            .bind(listener)
            .bind(filter.acknowledged_too)
            .bind(crate::delivering::retriable_since(now))
            .fetch_one(&mut *connection)
            .await
            .map_err(unreachable)?;
        let listeners = sqlx::query(REFUSING_LISTENERS)
            .bind(filter.acknowledged_too)
            .fetch_all(&mut *connection)
            .await
            .map_err(unreachable)?;

        Ok(DeadLettersFound {
            letters: letters
                .iter()
                .map(dead_letter_in)
                .collect::<Result<_, _>>()?,
            matching: counted.try_get("matching").map_err(unreachable)?,
            too_old: counted.try_get("too_old").map_err(unreachable)?,
            listeners: listeners
                .iter()
                .map(|row| {
                    let listener: String = row.try_get("listener").map_err(unreachable)?;
                    Ok((
                        ListenerName::parse(&listener)
                            .map_err(|why| DeliveryError::Unnamed(why.to_string()))?,
                        row.try_get("refused").map_err(unreachable)?,
                    ))
                })
                .collect::<Result<_, DeliveryError>>()?,
        })
    }

    async fn dead_letters_summary(&self) -> Result<DeadLettersSummary, DeliveryError> {
        let summary = sqlx::query(DEAD_LETTERS_SUMMARY)
            .fetch_one(&self.pool)
            .await
            .map_err(unreachable)?;

        Ok(DeadLettersSummary {
            any: summary.try_get("any").map_err(unreachable)?,
            newest_not_acknowledged: summary
                .try_get("newest_not_acknowledged")
                .map_err(unreachable)?,
        })
    }

    async fn retry_all(
        &self,
        filter: &DeadLetterFilter,
        at: OffsetDateTime,
    ) -> Result<(), DeliveryError> {
        let listener = filter.listener.as_ref().map(ListenerName::as_str);
        transacting::postgres::retried(|| {
            sqlx::query(RETRY_ALL)
                .bind(listener)
                .bind(filter.acknowledged_too)
                .bind(crate::delivering::retriable_since(at))
                .bind(at)
                .execute(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        transacting::postgres::retried(|| {
            sqlx::query(NOTIFY).bind(FOR_EVERYONE).execute(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        Ok(())
    }

    async fn retry(&self, dead_letter: i64, at: OffsetDateTime) -> Result<(), DeliveryError> {
        transacting::postgres::retried(|| {
            sqlx::query(RETRY)
                .bind(dead_letter)
                .bind(at)
                .execute(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        transacting::postgres::retried(|| {
            sqlx::query(NOTIFY).bind(FOR_EVERYONE).execute(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_old_dead_letters(
        &self,
        before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, DeliveryError> {
        let mut forgotten = 0;
        for forgetting in [FORGET_OLD_ACKNOWLEDGED, FORGET_WHAT_OLD_UNACKNOWLEDGED_TOLD] {
            forgotten += transacting::postgres::retried(|| {
                sqlx::query(forgetting)
                    .bind(before)
                    .bind(at_most)
                    .execute(&self.pool)
            })
            .await
            .map_err(unreachable)?
            .rows_affected();
        }

        Ok(forgotten)
    }

    async fn acknowledge(&self, dead_letter: i64, at: OffsetDateTime) -> Result<(), DeliveryError> {
        transacting::postgres::retried(|| {
            sqlx::query(ACKNOWLEDGE)
                .bind(dead_letter)
                .bind(at)
                .execute(&self.pool)
        })
        .await
        .map_err(unreachable)?;

        Ok(())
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
