use async_trait::async_trait;
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use tokio::sync::{Mutex, broadcast};
use uuid::Uuid;

use crate::delivering::{CLAIM_FOR, Claim, Deliveries, DeliveryError, Queued};
use crate::listening::{ListenerName, Wakes, Woken};
use crate::message::{Conversation, Message, MessageId};
use crate::routing::RoutingKey;

const LEDGER: &str = "_sqlx_migrations_deliveries";

const ENQUEUE: &str = "
    INSERT INTO deliveries
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, due_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
    ON CONFLICT (listener, message_id) DO NOTHING
";

const CLAIM_DUE: &str = "
    UPDATE deliveries
    SET claimed_until = ?2, claim = ?4
    WHERE delivery IN (
        SELECT delivery
        FROM deliveries
        WHERE listener = ?5 AND due_at <= ?1 AND (claimed_until IS NULL OR claimed_until < ?1)
        ORDER BY delivery
        LIMIT ?3
    )
    RETURNING delivery, listener, message_id, conversation, caused_by, routing_key, payload,
              occurred_at, attempts
";

const HANDLED: &str = "DELETE FROM deliveries WHERE delivery = ?1 AND claim = ?2";

const REFUSED: &str = "
    UPDATE deliveries
    SET attempts = attempts + 1, due_at = ?2, claimed_until = NULL, claim = NULL,
        last_refusal = ?3
    WHERE delivery = ?1 AND claim = ?4
";

const WAITING: &str = "SELECT count(*) FROM deliveries";

pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/sqlite");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

pub struct SqliteDeliveries {
    pool: SqlitePool,
    waking: broadcast::Sender<Woken>,
    /// SQLite lets one write at a time, so the deliveries' writes wait their turn here
    /// rather than for the file's lock, which a busy instance can hold past its timeout.
    writing: Mutex<()>,
}

/// How many wake-ups are held for a consumer behind; past it, it is told to look for everyone.
const WAKES_HELD: usize = 1024;

struct Waking(broadcast::Receiver<Woken>);

#[async_trait]
impl Wakes for Waking {
    async fn woken(&mut self) -> Woken {
        match self.0.recv().await {
            Ok(woken) => woken,
            Err(broadcast::error::RecvError::Lagged(_)) => Woken::Everyone,
            Err(broadcast::error::RecvError::Closed) => std::future::pending().await,
        }
    }
}

impl SqliteDeliveries {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            waking: broadcast::channel(WAKES_HELD).0,
            writing: Mutex::new(()),
        }
    }

    fn wake(&self, deliveries: &[(ListenerName, Message)]) {
        for listener in crate::delivering::waiting_listeners(deliveries) {
            let _ = self.waking.send(Woken::For(listener.clone()));
        }
    }
}

async fn enqueued_within(
    transaction: &mut sqlx::SqliteConnection,
    deliveries: &[(ListenerName, Message)],
) -> Result<(), DeliveryError> {
    for (listener, message) in deliveries {
        sqlx::query(ENQUEUE)
            .bind(listener.as_str())
            .bind(written_uuid(&message.id))
            .bind(written_uuid(&message.conversation.as_message_id()))
            .bind(message.caused_by.as_ref().map(written_uuid))
            .bind(message.routing.to_string())
            .bind(message.payload.to_string())
            .bind(clock::in_microseconds(message.occurred_at))
            .execute(&mut *transaction)
            .await
            .map_err(unreachable)?;
    }

    Ok(())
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

fn uuid(delivery: i64, named: &str, written: &str) -> Result<Uuid, DeliveryError> {
    Uuid::parse_str(written).map_err(|why| unreadable(delivery, format!("{named}: {why}")))
}

fn message_in(
    row: &SqliteRow,
    delivery: i64,
) -> Result<(ListenerName, Message, i32), DeliveryError> {
    let listener: String = row.try_get("listener").map_err(unreachable)?;
    let id: String = row.try_get("message_id").map_err(unreachable)?;
    let conversation: String = row.try_get("conversation").map_err(unreachable)?;
    let caused_by: Option<String> = row.try_get("caused_by").map_err(unreachable)?;
    let routing: String = row.try_get("routing_key").map_err(unreachable)?;
    let payload: String = row.try_get("payload").map_err(unreachable)?;
    let occurred_at: i64 = row.try_get("occurred_at").map_err(unreachable)?;
    let attempts: i32 = row.try_get("attempts").map_err(unreachable)?;

    Ok((
        ListenerName::parse(&listener).map_err(|why| unreadable(delivery, why))?,
        Message {
            id: MessageId::of(uuid(delivery, "message_id", &id)?),
            routing: RoutingKey::parse(&routing).map_err(|why| unreadable(delivery, why))?,
            conversation: Conversation::begun_by(MessageId::of(uuid(
                delivery,
                "conversation",
                &conversation,
            )?)),
            caused_by: caused_by
                .map(|caused| uuid(delivery, "caused_by", &caused).map(MessageId::of))
                .transpose()?,
            occurred_at: clock::from_microseconds(occurred_at)
                .ok_or_else(|| unreadable(delivery, format!("occurred_at: {occurred_at}")))?,
            payload: serde_json::from_str(&payload)
                .map_err(|why| unreadable(delivery, format!("payload: {why}")))?,
        },
        attempts,
    ))
}

fn written_uuid(id: &MessageId) -> String {
    id.as_uuid().hyphenated().to_string()
}

fn written_claim(claim: &Claim) -> String {
    claim.as_uuid().hyphenated().to_string()
}

#[async_trait]
impl Deliveries for SqliteDeliveries {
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
        let _writing = self.writing.lock().await;
        let mut transaction = self.pool.begin().await.map_err(unreachable)?;
        crate::deliveries::sqlite::enqueued_within(&mut transaction, deliveries).await?;
        transaction.commit().await.map_err(unreachable)?;
        self.wake(deliveries);

        Ok(())
    }

    async fn claim_due(
        &self,
        listener: &ListenerName,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<Vec<Queued>, DeliveryError> {
        let _writing = self.writing.lock().await;
        let claim = Claim::drawn();
        let claimed = sqlx::query(CLAIM_DUE)
            .bind(clock::in_microseconds(now))
            .bind(clock::in_microseconds(now + CLAIM_FOR))
            .bind(at_most)
            .bind(written_claim(&claim))
            .bind(listener.as_str())
            .fetch_all(&self.pool)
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
        let _writing = self.writing.lock().await;
        sqlx::query(HANDLED)
            .bind(queued.id)
            .bind(written_claim(&queued.claim))
            .execute(&self.pool)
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
        let _writing = self.writing.lock().await;
        sqlx::query(REFUSED)
            .bind(queued.id)
            .bind(clock::in_microseconds(again_at))
            .bind(why)
            .bind(written_claim(&queued.claim))
            .execute(&self.pool)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn give_up(
        &self,
        queued: &Queued,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        let _writing = self.writing.lock().await;
        let mut transaction = self.pool.begin().await.map_err(unreachable)?;

        let gone = sqlx::query(HANDLED)
            .bind(queued.id)
            .bind(written_claim(&queued.claim))
            .execute(&mut *transaction)
            .await
            .map_err(unreachable)?;
        if gone.rows_affected() == 0 {
            return Ok(());
        }
        crate::deliveries::sqlite::enqueued_within(&mut transaction, announced).await?;
        transaction.commit().await.map_err(unreachable)?;
        self.wake(announced);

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
        Ok(Box::new(Waking(self.waking.subscribe())))
    }
}
