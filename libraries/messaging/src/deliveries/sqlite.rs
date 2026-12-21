use async_trait::async_trait;
use clock::text;
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use tokio::sync::{Mutex, broadcast};
use uuid::Uuid;

use crate::delivering::{
    CLAIM_FOR, Claim, DeadLetter, DeadLetterFilter, DeadLettersFound, DeadLettersSummary,
    Deliveries, DeliveryError, Queued,
};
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

const BURY: &str = "
    INSERT INTO dead_letters
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at,
         attempts, why, given_up_at)
    SELECT listener, message_id, conversation, caused_by, routing_key, payload, occurred_at,
           attempts + 1, ?2, ?3
    FROM deliveries
    WHERE delivery = ?1 AND claim = ?4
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
    WHERE (?1 IS NULL OR listener = ?1) AND (?2 OR acknowledged_at IS NULL)
    ORDER BY dead_letter DESC
    LIMIT ?3
";

const DEAD_LETTERS_COUNTED: &str = "
    SELECT count(*) AS matching, count(CASE WHEN occurred_at < ?3 THEN 1 END) AS too_old
    FROM dead_letters
    WHERE (?1 IS NULL OR listener = ?1) AND (?2 OR acknowledged_at IS NULL)
";

const REFUSING_LISTENERS: &str = "
    SELECT listener, count(*) AS refused
    FROM dead_letters
    WHERE ?1 OR acknowledged_at IS NULL
    GROUP BY listener
    ORDER BY refused DESC, listener
";

const DEAD_LETTERS_SUMMARY: &str = "
    SELECT EXISTS (SELECT 1 FROM dead_letters) AS any,
           (SELECT max(dead_letter) FROM dead_letters WHERE acknowledged_at IS NULL)
               AS newest_not_acknowledged
";

const REQUEUE_ALL: &str = "
    INSERT INTO deliveries
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, due_at)
    SELECT listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, ?4
    FROM dead_letters
    WHERE (?1 IS NULL OR listener = ?1) AND (?2 OR acknowledged_at IS NULL)
      AND occurred_at >= ?3
    ORDER BY dead_letter
    ON CONFLICT (listener, message_id) DO NOTHING
";

const UNBURY_ALL: &str = "
    DELETE FROM dead_letters
    WHERE (?1 IS NULL OR listener = ?1) AND (?2 OR acknowledged_at IS NULL)
      AND occurred_at >= ?3
";

const REQUEUE: &str = "
    INSERT INTO deliveries
        (listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, due_at)
    SELECT listener, message_id, conversation, caused_by, routing_key, payload, occurred_at, ?2
    FROM dead_letters
    WHERE dead_letter = ?1
    ON CONFLICT (listener, message_id) DO NOTHING
";

const UNBURY: &str = "DELETE FROM dead_letters WHERE dead_letter = ?1";

const ACKNOWLEDGE: &str = "
    UPDATE dead_letters
    SET acknowledged_at = coalesce(acknowledged_at, ?2)
    WHERE dead_letter = ?1
";

const FORGET_OLD_ACKNOWLEDGED: &str = "
    DELETE FROM dead_letters
    WHERE dead_letter IN (
        SELECT dead_letter FROM dead_letters
        WHERE occurred_at < ?1 AND acknowledged_at IS NOT NULL
        ORDER BY dead_letter
        LIMIT ?2
    )
";

const FORGET_WHAT_OLD_UNACKNOWLEDGED_TOLD: &str = "
    UPDATE dead_letters
    SET payload = 'null'
    WHERE dead_letter IN (
        SELECT dead_letter FROM dead_letters
        WHERE occurred_at < ?1 AND acknowledged_at IS NULL AND payload <> 'null'
        ORDER BY dead_letter
        LIMIT ?2
    )
";

const BEGIN_WRITING: &str = "BEGIN IMMEDIATE";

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
            .bind(text::to_text(message.occurred_at))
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

fn dead_letter_in(row: &SqliteRow) -> Result<DeadLetter, DeliveryError> {
    let id: i64 = row.try_get("dead_letter").map_err(unreachable)?;
    let (listener, message, attempts) = message_in(row, id)?;
    let why: String = row.try_get("why").map_err(unreachable)?;
    let given_up_at: String = row.try_get("given_up_at").map_err(unreachable)?;
    let acknowledged_at: Option<String> = row.try_get("acknowledged_at").map_err(unreachable)?;

    Ok(DeadLetter {
        id,
        listener,
        message,
        attempts,
        why,
        given_up_at: text::read(&given_up_at)
            .ok_or_else(|| unreadable(id, format!("given_up_at: {given_up_at}")))?,
        acknowledged_at: acknowledged_at
            .map(|written| {
                text::read(&written)
                    .ok_or_else(|| unreadable(id, format!("acknowledged_at: {written}")))
            })
            .transpose()?,
    })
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
    let occurred_at: String = row.try_get("occurred_at").map_err(unreachable)?;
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
            occurred_at: text::read(&occurred_at)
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
            .bind(text::to_text(now))
            .bind(text::to_text(now + CLAIM_FOR))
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
            .bind(text::to_text(again_at))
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
        why: &str,
        at: OffsetDateTime,
        announced: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        let _writing = self.writing.lock().await;
        let mut transaction = self.pool.begin().await.map_err(unreachable)?;

        sqlx::query(BURY)
            .bind(queued.id)
            .bind(why)
            .bind(text::to_text(at))
            .bind(written_claim(&queued.claim))
            .execute(&mut *transaction)
            .await
            .map_err(unreachable)?;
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
            .bind(text::to_text(crate::delivering::retriable_since(now)))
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
        let since = text::to_text(crate::delivering::retriable_since(at));
        let _writing = self.writing.lock().await;
        let mut transaction = self
            .pool
            .begin_with(BEGIN_WRITING)
            .await
            .map_err(unreachable)?;

        sqlx::query(REQUEUE_ALL)
            .bind(listener)
            .bind(filter.acknowledged_too)
            .bind(&since)
            .bind(text::to_text(at))
            .execute(&mut *transaction)
            .await
            .map_err(unreachable)?;
        sqlx::query(UNBURY_ALL)
            .bind(listener)
            .bind(filter.acknowledged_too)
            .bind(&since)
            .execute(&mut *transaction)
            .await
            .map_err(unreachable)?;

        transaction.commit().await.map_err(unreachable)?;

        let _ = self.waking.send(Woken::Everyone);

        Ok(())
    }

    async fn retry(&self, dead_letter: i64, at: OffsetDateTime) -> Result<(), DeliveryError> {
        let _writing = self.writing.lock().await;
        let mut transaction = self
            .pool
            .begin_with(BEGIN_WRITING)
            .await
            .map_err(unreachable)?;

        sqlx::query(REQUEUE)
            .bind(dead_letter)
            .bind(text::to_text(at))
            .execute(&mut *transaction)
            .await
            .map_err(unreachable)?;
        sqlx::query(UNBURY)
            .bind(dead_letter)
            .execute(&mut *transaction)
            .await
            .map_err(unreachable)?;

        transaction.commit().await.map_err(unreachable)?;

        let _ = self.waking.send(Woken::Everyone);

        Ok(())
    }

    async fn acknowledge(&self, dead_letter: i64, at: OffsetDateTime) -> Result<(), DeliveryError> {
        let _writing = self.writing.lock().await;
        sqlx::query(ACKNOWLEDGE)
            .bind(dead_letter)
            .bind(text::to_text(at))
            .execute(&self.pool)
            .await
            .map_err(unreachable)?;

        Ok(())
    }

    async fn forget_old_dead_letters(
        &self,
        before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, DeliveryError> {
        let _writing = self.writing.lock().await;
        let mut forgotten = 0;
        for forgetting in [FORGET_OLD_ACKNOWLEDGED, FORGET_WHAT_OLD_UNACKNOWLEDGED_TOLD] {
            forgotten += sqlx::query(forgetting)
                .bind(text::to_text(before))
                .bind(at_most)
                .execute(&self.pool)
                .await
                .map_err(unreachable)?
                .rows_affected();
        }

        Ok(forgotten)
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
