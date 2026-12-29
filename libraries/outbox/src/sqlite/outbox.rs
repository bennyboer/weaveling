use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use messaging::sqlite::MessageRow;
use messaging::{Claim, Message, Notifications, Publisher};
use sqlx::{Row, SqlitePool};
use time::OffsetDateTime;
use tokio::sync::watch;
use transactions::Transaction;

use crate::outbox::{Backlog, CLAIM_FOR, Delivered, Origin, Outbox, OutboxError};
use crate::sqlite::enqueuing;

const CLAIM: &str = "
    UPDATE outbox
    SET claimed_until = ?2, claim = ?4
    WHERE entry IN (
        SELECT entry
        FROM outbox
        WHERE published_at IS NULL AND (claimed_until IS NULL OR claimed_until < ?1)
        ORDER BY entry
        LIMIT ?3
    )
    RETURNING entry, message_id, conversation, caused_by, routing_key, payload, occurred_at
";

const MARK_PUBLISHED: &str = "
    UPDATE outbox
    SET published_at = ?2
    WHERE entry IN (SELECT value FROM json_each(?1)) AND claim = ?3
";

const RELEASE: &str = "
    UPDATE outbox
    SET claimed_until = NULL, claim = NULL
    WHERE entry IN (SELECT value FROM json_each(?1)) AND claim = ?2 AND published_at IS NULL
";

const DELETE_PUBLISHED: &str = "
    DELETE FROM outbox
    WHERE entry IN (
        SELECT entry
        FROM outbox
        WHERE published_at IS NOT NULL AND published_at < ?1
        ORDER BY entry
        LIMIT ?2
    )
";

const BACKLOG: &str =
    "SELECT count(*) AS entries, min(occurred_at) AS oldest FROM outbox WHERE published_at IS NULL";

const DELETE_NEVER_PUBLISHED: &str = "
    DELETE FROM outbox
    WHERE entry IN (
        SELECT entry
        FROM outbox
        WHERE published_at IS NULL AND occurred_at < ?1
        ORDER BY entry
        LIMIT ?2
    )
";

pub struct SqliteOutbox {
    pool: SqlitePool,
    publisher: Arc<dyn Publisher>,
    clock: Arc<dyn Clock>,
}

struct Enqueued(watch::Receiver<u64>);

#[async_trait]
impl Notifications for Enqueued {
    async fn wait(&mut self) {
        _ = self.0.changed().await;
    }
}

impl SqliteOutbox {
    pub fn new(pool: SqlitePool, publisher: Arc<dyn Publisher>, clock: Arc<dyn Clock>) -> Self {
        Self {
            pool,
            publisher,
            clock,
        }
    }

    async fn mark_published(&self, entries: &[i64], claim: Claim) -> Result<(), OutboxError> {
        if entries.is_empty() {
            return Ok(());
        }
        sqlx::query(MARK_PUBLISHED)
            .bind(serde_json::to_string(entries).expect("entry numbers are plain data"))
            .bind(clock::in_microseconds(self.clock.now()))
            .bind(written_claim(claim))
            .execute(&self.pool)
            .await
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        Ok(())
    }

    async fn release(&self, entries: &[i64], claim: Claim) {
        if entries.is_empty() {
            return;
        }
        let released = sqlx::query(RELEASE)
            .bind(serde_json::to_string(entries).expect("entry numbers are plain data"))
            .bind(written_claim(claim))
            .execute(&self.pool)
            .await;

        if let Err(failure) = released {
            tracing::warn!(error = %failure, "claims left after a refusal run out in their own time");
        }
    }
}

fn written_claim(claim: Claim) -> String {
    claim.as_uuid().hyphenated().to_string()
}

#[async_trait]
impl Outbox for SqliteOutbox {
    async fn enqueue_within(
        &self,
        transaction: &mut Transaction,
        origin: Origin<'_>,
        message: &Message,
    ) -> Result<(), OutboxError> {
        crate::sqlite::enqueue(transaction, origin, message).await
    }

    async fn deliver(&self, at_most: i64) -> Result<Delivered, OutboxError> {
        let (now, claim) = (self.clock.now(), Claim::drawn());
        let claimed = sqlx::query_as::<_, Waiting>(CLAIM)
            .bind(clock::in_microseconds(now))
            .bind(clock::in_microseconds(now + CLAIM_FOR))
            .bind(at_most)
            .bind(written_claim(claim))
            .fetch_all(&self.pool)
            .await
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        let mut waiting = claimed
            .into_iter()
            .map(Waiting::read)
            .collect::<Result<Vec<_>, _>>()?;
        waiting.sort_by_key(|(entry, _)| *entry);

        let (entries, messages): (Vec<i64>, Vec<Message>) = waiting.into_iter().unzip();
        let handed = match self.publisher.publish_all(messages).await {
            Ok(()) => entries.len(),
            Err(stopped) => {
                tracing::warn!(entry = entries[stopped.at], error = %stopped.why, "an outbox entry could not be published");
                stopped.at
            }
        };
        self.mark_published(&entries[..handed], claim).await?;
        self.release(&entries[handed..], claim).await;

        Ok(Delivered {
            published: handed,
            refused: usize::from(handed < entries.len()),
        })
    }

    async fn delete_published(
        &self,
        before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, OutboxError> {
        let gone = sqlx::query(DELETE_PUBLISHED)
            .bind(clock::in_microseconds(before))
            .bind(at_most)
            .execute(&self.pool)
            .await
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        Ok(gone.rows_affected())
    }

    async fn delete_never_published(
        &self,
        happened_before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, OutboxError> {
        let gone = sqlx::query(DELETE_NEVER_PUBLISHED)
            .bind(clock::in_microseconds(happened_before))
            .bind(at_most)
            .execute(&self.pool)
            .await
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        Ok(gone.rows_affected())
    }

    async fn backlog(&self) -> Result<Backlog, OutboxError> {
        let row = sqlx::query(BACKLOG)
            .fetch_one(&self.pool)
            .await
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;
        let entries: i64 = row
            .try_get("entries")
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;
        let oldest: Option<i64> = row
            .try_get("oldest")
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        Ok(Backlog {
            entries: u64::try_from(entries).unwrap_or(0),
            oldest_happened_at: oldest.and_then(clock::from_microseconds),
        })
    }

    async fn notifications(&self) -> Result<Box<dyn Notifications>, OutboxError> {
        Ok(Box::new(Enqueued(enqueuing::hearing_enqueued(
            self.pool.connect_options().get_filename(),
        ))))
    }
}

/// An entry the relay claimed, with the message it holds.
#[derive(sqlx::FromRow)]
struct Waiting {
    entry: i64,
    #[sqlx(flatten)]
    message: MessageRow,
}

impl Waiting {
    /// The entry's number and its message, as read back.
    fn read(self) -> Result<(i64, Message), OutboxError> {
        let entry = self.entry;
        let message = Message::try_from(self.message).map_err(|why| OutboxError::Unreadable {
            entry,
            why: why.to_string(),
        })?;

        Ok((entry, message))
    }
}
