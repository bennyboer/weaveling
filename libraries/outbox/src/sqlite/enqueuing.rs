use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use messaging::Message;
use tokio::sync::watch;
use transactions::Transaction;

use crate::outbox::{Origin, OutboxError};

use crate::sqlite;

/// What rings once a message is enqueued, for each database file, so only its own relay wakes.
static ENQUEUED: LazyLock<Mutex<HashMap<PathBuf, watch::Sender<u64>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn ringing(file: &Path) -> watch::Sender<u64> {
    ENQUEUED
        .lock()
        .expect("nothing panics holding what rings")
        .entry(file.to_path_buf())
        .or_insert_with(|| watch::channel(0).0)
        .clone()
}

pub(crate) fn hearing_enqueued(file: &Path) -> watch::Receiver<u64> {
    crate::sqlite::enqueuing::ringing(file).subscribe()
}

const ENQUEUE: &str = "
    INSERT INTO outbox
        (aggregate, kind, version, message_id, conversation, caused_by,
         routing_key, payload, occurred_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
";

const FORGET_PUBLISHED_STATES: &str = "
    DELETE FROM outbox
    WHERE aggregate = ?1 AND kind = ?2 AND routing_key = ?3 AND published_at IS NOT NULL
";

const FORGET_PUBLISHED: &str =
    "DELETE FROM outbox WHERE aggregate = ?1 AND kind = ?2 AND published_at IS NOT NULL";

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
        .execute(transactions::sqlite::connection(transaction)?)
        .await
        .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;

    Ok(())
}

/// What `Outbox::enqueue_within` does on SQLite, for a store in the same database that holds no outbox.
pub async fn enqueue(
    transaction: &mut Transaction,
    origin: Origin<'_>,
    message: &Message,
) -> Result<(), OutboxError> {
    if message.routing.carries_a_state() {
        sqlx::query(FORGET_PUBLISHED_STATES)
            .bind(origin.aggregate)
            .bind(origin.kind)
            .bind(message.routing.to_string())
            .execute(transactions::sqlite::connection(transaction)?)
            .await
            .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;
    }
    sqlx::query(ENQUEUE)
        .bind(origin.aggregate)
        .bind(origin.kind)
        .bind(origin.version.map(sqlite::as_integer))
        .bind(message.id.as_uuid().hyphenated().to_string())
        .bind(
            message
                .conversation
                .as_message_id()
                .as_uuid()
                .hyphenated()
                .to_string(),
        )
        .bind(
            message
                .caused_by
                .map(|caused| caused.as_uuid().hyphenated().to_string()),
        )
        .bind(message.routing.to_string())
        .bind(message.payload.to_string())
        .bind(clock::in_microseconds(message.occurred_at))
        .execute(transactions::sqlite::connection(transaction)?)
        .await
        .map_err(|failure| OutboxError::Unreachable(failure.to_string()))?;
    let rung = crate::sqlite::enqueuing::ringing(&transactions::sqlite::file(transaction)?);
    transaction.after_commit(async move { rung.send_modify(|rung| *rung = rung.wrapping_add(1)) });

    Ok(())
}
