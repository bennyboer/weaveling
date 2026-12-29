use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use messaging::postgres::MessageRow;
use messaging::{Claim, Message, Notifications, Publisher};
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::outbox::{Backlog, CLAIM_FOR, Delivered, Origin, Outbox, OutboxError};

const CHANNEL: &str = "outbox_waiting_";

const CLAIM: &str = "
    WITH waiting AS (
        SELECT entry
        FROM outbox
        WHERE published_at IS NULL AND (claimed_until IS NULL OR claimed_until < $1)
        ORDER BY entry
        LIMIT $3
        FOR UPDATE SKIP LOCKED
    )
    UPDATE outbox
    SET claimed_until = $2, claim = $4
    WHERE entry IN (SELECT entry FROM waiting)
    RETURNING entry, message_id, conversation, caused_by, routing_key, payload, occurred_at
";

const MARK_PUBLISHED: &str =
    "UPDATE outbox SET published_at = $2 WHERE entry = ANY($1) AND claim = $3";

const RELEASE: &str = "
    UPDATE outbox
    SET claimed_until = NULL, claim = NULL
    WHERE entry = ANY($1) AND claim = $2 AND published_at IS NULL
";

const DELETE_PUBLISHED: &str = "
    DELETE FROM outbox
    WHERE entry IN (
        SELECT entry
        FROM outbox
        WHERE published_at IS NOT NULL AND published_at < $1
        ORDER BY entry
        LIMIT $2
    )
";

const BACKLOG: &str =
    "SELECT count(*) AS entries, min(occurred_at) AS oldest FROM outbox WHERE published_at IS NULL";

const DELETE_NEVER_PUBLISHED: &str = "
    DELETE FROM outbox
    WHERE entry IN (
        SELECT entry
        FROM outbox
        WHERE published_at IS NULL AND occurred_at < $1
        ORDER BY entry
        LIMIT $2
    )
";

pub struct PostgresOutbox {
    pool: PgPool,
    publisher: Arc<dyn Publisher>,
    clock: Arc<dyn Clock>,
}

impl PostgresOutbox {
    pub fn new(pool: PgPool, publisher: Arc<dyn Publisher>, clock: Arc<dyn Clock>) -> Self {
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
        transactions::postgres::retried(|| {
            sqlx::query(MARK_PUBLISHED)
                .bind(entries)
                .bind(clock::in_microseconds(self.clock.now()))
                .bind(claim.as_uuid())
                .execute(&self.pool)
        })
        .await
        .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        Ok(())
    }

    async fn release(&self, entries: &[i64], claim: Claim) {
        if entries.is_empty() {
            return;
        }
        let released = transactions::postgres::retried(|| {
            sqlx::query(RELEASE)
                .bind(entries)
                .bind(claim.as_uuid())
                .execute(&self.pool)
        })
        .await;

        if let Err(failure) = released {
            tracing::warn!(error = %failure, "claims left after a refusal run out in their own time");
        }
    }
}

#[async_trait]
impl Outbox for PostgresOutbox {
    async fn enqueue_within(
        &self,
        transaction: &mut Transaction,
        origin: Origin<'_>,
        message: &Message,
    ) -> Result<(), OutboxError> {
        crate::postgres::enqueue(transaction, origin, message).await
    }

    async fn deliver(&self, at_most: i64) -> Result<Delivered, OutboxError> {
        let (now, claim) = (self.clock.now(), Claim::drawn());
        let claimed = transactions::postgres::retried(|| {
            sqlx::query_as::<_, Waiting>(CLAIM)
                .bind(clock::in_microseconds(now))
                .bind(clock::in_microseconds(now + CLAIM_FOR))
                .bind(at_most)
                .bind(claim.as_uuid())
                .fetch_all(&self.pool)
        })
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
        let gone = transactions::postgres::retried(|| {
            sqlx::query(DELETE_PUBLISHED)
                .bind(clock::in_microseconds(before))
                .bind(at_most)
                .execute(&self.pool)
        })
        .await
        .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        Ok(gone.rows_affected())
    }

    async fn delete_never_published(
        &self,
        happened_before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, OutboxError> {
        let gone = transactions::postgres::retried(|| {
            sqlx::query(DELETE_NEVER_PUBLISHED)
                .bind(clock::in_microseconds(happened_before))
                .bind(at_most)
                .execute(&self.pool)
        })
        .await
        .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        Ok(gone.rows_affected())
    }

    async fn backlog(&self) -> Result<Backlog, OutboxError> {
        let row = transactions::postgres::retried(|| sqlx::query(BACKLOG).fetch_one(&self.pool))
            .await
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;
        let entries: i64 = column(&row, "entries", 0)?;
        let oldest: Option<i64> = column(&row, "oldest", 0)?;

        Ok(Backlog {
            entries: u64::try_from(entries).unwrap_or(0),
            oldest_happened_at: oldest.and_then(clock::from_microseconds),
        })
    }

    async fn notifications(&self) -> Result<Box<dyn Notifications>, OutboxError> {
        let listening = messaging::listening_to(&self.pool, CHANNEL)
            .await
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

        Ok(Box::new(listening))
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

fn column<'row, T>(row: &'row PgRow, named: &'static str, entry: i64) -> Result<T, OutboxError>
where
    T: sqlx::Decode<'row, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>,
{
    row.try_get(named)
        .map_err(|failure| OutboxError::Unreadable {
            entry,
            why: format!("{named}: {failure}"),
        })
}
