use std::sync::Arc;

use runtime::Task;
use time::{Duration, OffsetDateTime};
use tokio::sync::watch;

use messaging::Notifications;

use crate::outbox::{KEPT_FOR, Outbox};

#[derive(Debug, Clone, Copy)]
pub struct Cadence {
    pub deliver_every: std::time::Duration,
    pub deliver_at_most: i64,
    pub sweep_every: std::time::Duration,
    pub sweep_at_most: i64,
    pub kept_for: Duration,
}

impl Default for Cadence {
    fn default() -> Self {
        Self {
            deliver_every: std::time::Duration::from_secs(5),
            deliver_at_most: 128,
            sweep_every: std::time::Duration::from_secs(60 * 60),
            sweep_at_most: 1_000,
            kept_for: KEPT_FOR,
        }
    }
}

pub struct RelayTask {
    stopping: watch::Sender<bool>,
    delivering: Task<()>,
    sweeping: Task<()>,
}

impl RelayTask {
    pub fn started(outbox: Arc<dyn Outbox>, cadence: Cadence) -> Self {
        let (stopping, stopped) = watch::channel(false);

        Self {
            delivering: runtime::spawn(delivering(outbox.clone(), cadence, stopped.clone())),
            sweeping: runtime::spawn(sweeping(outbox, cadence, stopped)),
            stopping,
        }
    }

    pub async fn stop(self) {
        let _ = self.stopping.send(true);
        let _ = self.delivering.await;
        let _ = self.sweeping.await;
    }
}

async fn delivering(outbox: Arc<dyn Outbox>, cadence: Cadence, mut stopped: watch::Receiver<bool>) {
    let mut notifications = match outbox.notifications().await {
        Ok(listening) => Some(listening),
        Err(why) => {
            tracing::warn!(
                error = %why,
                "the outbox cannot be listened to, so delivery falls back to polling alone"
            );

            None
        }
    };

    loop {
        if delivered_a_full_batch(outbox.as_ref(), cadence).await && !*stopped.borrow() {
            continue;
        }

        if !notified(cadence.deliver_every, notifications.as_mut(), &mut stopped).await {
            break;
        }
    }
}

async fn delivered_a_full_batch(outbox: &dyn Outbox, cadence: Cadence) -> bool {
    match outbox.deliver(cadence.deliver_at_most).await {
        Ok(delivered) => {
            if delivered.refused > 0 {
                tracing::warn!(
                    published = delivered.published,
                    refused = delivered.refused,
                    "the outbox could not hand everything over"
                );
            }

            delivered.published as i64 >= cadence.deliver_at_most
        }
        Err(why) => {
            tracing::error!(error = %why, "the outbox could not be drained");

            false
        }
    }
}

async fn notified(
    within: std::time::Duration,
    notifications: Option<&mut Box<dyn Notifications>>,
    stopped: &mut watch::Receiver<bool>,
) -> bool {
    let Some(notifications) = notifications else {
        return waiting(within, stopped).await;
    };

    tokio::select! {
        _ = stopped.changed() => false,
        () = runtime::sleep(within) => true,
        () = notifications.wait() => true,
    }
}

async fn sweeping(outbox: Arc<dyn Outbox>, cadence: Cadence, mut stopped: watch::Receiver<bool>) {
    while waiting(cadence.sweep_every, &mut stopped).await {
        swept(outbox.as_ref(), cadence, &mut stopped).await;
    }
}

async fn swept(outbox: &dyn Outbox, cadence: Cadence, stopped: &mut watch::Receiver<bool>) -> u64 {
    let before = OffsetDateTime::now_utc() - cadence.kept_for;
    let mut gone = 0;

    while !*stopped.borrow() {
        match outbox.delete_published(before, cadence.sweep_at_most).await {
            Ok(taken) => {
                gone += taken;

                if taken < cadence.sweep_at_most as u64 {
                    break;
                }
            }
            Err(why) => {
                tracing::error!(error = %why, "the outbox could not be swept");
                break;
            }
        }
    }

    if gone > 0 {
        tracing::info!(gone, "swept published outbox entries");
    }

    gone + swept_never_published(outbox, cadence, before, stopped).await
}

async fn swept_never_published(
    outbox: &dyn Outbox,
    cadence: Cadence,
    before: OffsetDateTime,
    stopped: &mut watch::Receiver<bool>,
) -> u64 {
    let mut lost = 0;

    while !*stopped.borrow() {
        match outbox
            .delete_never_published(before, cadence.sweep_at_most)
            .await
        {
            Ok(taken) => {
                lost += taken;

                if taken < cadence.sweep_at_most as u64 {
                    break;
                }
            }
            Err(why) => {
                tracing::error!(error = %why, "the outbox could not be swept of what it never published");
                break;
            }
        }
    }

    if lost > 0 {
        tracing::error!(lost, "deleted outbox entries that could never be published");
    }

    lost
}

async fn waiting(every: std::time::Duration, stopped: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        _ = stopped.changed() => false,
        () = runtime::sleep(every) => true,
    }
}

#[cfg(test)]
mod in_memory_tests {
    use std::sync::Arc;

    use clock::FixedClock;
    use messaging::{FakePublisher, Message, RoutingKey};

    use super::*;
    use crate::InMemoryOutbox;

    fn a_waiting_message() -> Message {
        Message::opening(
            RoutingKey::parse("scene.idea.linked").expect("a plain key is fine"),
            serde_json::json!({ "scene": "scene_1", "idea": "idea_1" }),
            OffsetDateTime::now_utc(),
        )
    }

    async fn until(what: impl Fn() -> bool) -> bool {
        for _ in 0..200 {
            if what() {
                return true;
            }

            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }

        false
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_backlog_larger_than_one_batch_is_relayed_without_waiting_for_the_poll() {
        // given: more messages waiting than one batch takes
        let heard = Arc::new(FakePublisher::default());
        let outbox = Arc::new(InMemoryOutbox::new(
            heard.clone(),
            Arc::new(FixedClock::new(clock::at(2_000))),
        ));
        for _ in 0..5 {
            outbox.enqueue(a_waiting_message());
        }

        // when: a relay starts that takes two at a time and polls once an hour
        let relay = RelayTask::started(
            outbox,
            Cadence {
                deliver_every: std::time::Duration::from_secs(60 * 60),
                deliver_at_most: 2,
                ..Cadence::default()
            },
        );

        // then: it publishes all of them
        assert!(
            until(|| heard.heard().len() == 5).await,
            "the enqueueing woke the relay once, so what one batch left would wait for the poll"
        );
        relay.stop().await;
    }
}

#[cfg(all(test, feature = "postgres"))]
mod tests {
    use std::sync::Arc;

    use clock::{Clock, SystemClock};
    use messaging::{FakePublisher, Message, RoutingKey};
    use sqlx::PgPool;
    use test_harness::PostgresFixture;
    use transacting::{PostgresTransactions, Transactions};

    use super::*;
    use crate::outbox::Origin;
    use crate::postgres;
    use crate::postgres::PostgresOutbox;

    fn briskly() -> Cadence {
        Cadence {
            deliver_every: std::time::Duration::from_millis(10),
            sweep_every: std::time::Duration::from_millis(10),
            deliver_at_most: 16,
            sweep_at_most: 16,
            kept_for: Duration::days(90),
        }
    }

    async fn a_waiting_message(pool: &PgPool) {
        a_message_waiting_since(pool, OffsetDateTime::now_utc()).await;
    }

    async fn a_message_waiting_since(pool: &PgPool, happened: OffsetDateTime) {
        let mut transaction = PostgresTransactions::new(pool.clone())
            .begin()
            .await
            .expect("a transaction opens");
        postgres::enqueue(
            &mut transaction,
            Origin::unversioned("scene_1", "scene"),
            &Message::opening(
                RoutingKey::parse("scene.idea.linked").expect("a plain key is fine"),
                serde_json::json!({ "scene": "scene_1", "idea": "idea_1" }),
                happened,
            ),
        )
        .await
        .expect("enqueueing should succeed");
        transaction.finish().await.expect("the transaction commits");
    }

    async fn until(what: impl Fn() -> bool) -> bool {
        for _ in 0..200 {
            if what() {
                return true;
            }

            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }

        false
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_started_relay_delivers_without_being_asked() {
        // given: an outbox on postgres
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("relaying").await;
        crate::postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down");

        // and: a relay started on it
        let heard = Arc::new(FakePublisher::default());
        let relay = RelayTask::started(
            Arc::new(PostgresOutbox::new(
                pool.clone(),
                heard.clone(),
                Arc::new(SystemClock),
            )),
            briskly(),
        );

        // when: a message comes to wait
        a_waiting_message(&pool).await;

        // then: the relay publishes it unasked
        assert!(
            until(|| heard.heard().len() == 1).await,
            "nobody called deliver, so the task has to have done it itself"
        );

        relay.stop().await;
        fixture.cleanup().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_stopped_relay_delivers_nothing_more() {
        // given: an outbox on postgres
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("relaying").await;
        crate::postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down");

        // and: a relay started on it
        let heard = Arc::new(FakePublisher::default());
        let relay = RelayTask::started(
            Arc::new(PostgresOutbox::new(
                pool.clone(),
                heard.clone(),
                Arc::new(SystemClock),
            )),
            briskly(),
        );

        // and: a message it published
        a_waiting_message(&pool).await;
        assert!(until(|| heard.heard().len() == 1).await);

        // when: the relay is stopped and another message comes to wait
        relay.stop().await;
        a_waiting_message(&pool).await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // then: nothing more is published
        assert_eq!(
            heard.heard().len(),
            1,
            "a stopped relay must let go of the database, or shutdown would never finish"
        );

        // and: the other message stays waiting
        let waiting: i64 =
            sqlx::query_scalar("SELECT count(*) FROM outbox WHERE published_at IS NULL")
                .fetch_one(&pool)
                .await
                .expect("counting should succeed");
        assert_eq!(
            waiting, 1,
            "what it did not deliver is still there to deliver"
        );

        fixture.cleanup().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_sweep_clears_a_backlog_larger_than_one_batch() {
        // given: an outbox on postgres
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("sweeping").await;
        crate::postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down");

        // and: forty messages published long ago
        for _ in 0..40 {
            a_waiting_message(&pool).await;
        }
        sqlx::query("UPDATE outbox SET published_at = $1")
            .bind(clock::in_microseconds(
                SystemClock.now() - Duration::days(200),
            ))
            .execute(&pool)
            .await
            .expect("ageing the entries should succeed");

        // when: a sweep taking seven per batch runs
        let outbox = PostgresOutbox::new(
            pool.clone(),
            Arc::new(FakePublisher::default()),
            Arc::new(SystemClock),
        );
        let (_stopping, mut stopped) = watch::channel(false);

        let gone = swept(
            &outbox,
            Cadence {
                sweep_at_most: 7,
                ..briskly()
            },
            &mut stopped,
        )
        .await;

        // then: it deletes all forty
        assert_eq!(gone, 40, "one pass has to clear the backlog, not 7 of it");

        // and: none are left
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
            .fetch_one(&pool)
            .await
            .expect("counting should succeed");
        assert_eq!(
            left, 0,
            "a batch bounds each statement, never the work a pass is willing to do"
        );

        fixture.cleanup().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_sweep_asked_to_stop_stops_mid_backlog() {
        // given: an outbox on postgres
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("sweeping").await;
        crate::postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down");

        // and: ten messages published long ago
        for _ in 0..10 {
            a_waiting_message(&pool).await;
        }
        sqlx::query("UPDATE outbox SET published_at = $1")
            .bind(clock::in_microseconds(
                SystemClock.now() - Duration::days(200),
            ))
            .execute(&pool)
            .await
            .expect("ageing the entries should succeed");

        // and: a stop already asked for
        let outbox = PostgresOutbox::new(
            pool.clone(),
            Arc::new(FakePublisher::default()),
            Arc::new(SystemClock),
        );
        let (stopping, mut stopped) = watch::channel(false);
        stopping.send(true).expect("the receiver is still here");

        // when: a sweep runs
        let gone = swept(&outbox, briskly(), &mut stopped).await;

        // then: it deletes nothing
        assert_eq!(
            gone, 0,
            "a draining loop still has to let go when shutdown asks it to"
        );

        fixture.cleanup().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_sweep_takes_the_few_there_are_without_waiting_for_a_full_batch() {
        // given: an outbox on postgres
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("sweeping").await;
        crate::postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down");

        // and: three messages published long ago
        for _ in 0..3 {
            a_waiting_message(&pool).await;
        }
        sqlx::query("UPDATE outbox SET published_at = $1")
            .bind(clock::in_microseconds(
                SystemClock.now() - Duration::days(200),
            ))
            .execute(&pool)
            .await
            .expect("ageing the entries should succeed");

        // when: a sweep taking a thousand per batch runs
        let outbox = PostgresOutbox::new(
            pool.clone(),
            Arc::new(FakePublisher::default()),
            Arc::new(SystemClock),
        );
        let (_stopping, mut stopped) = watch::channel(false);

        let gone = swept(
            &outbox,
            Cadence {
                sweep_at_most: 1_000,
                ..briskly()
            },
            &mut stopped,
        )
        .await;

        // then: it deletes the three
        assert_eq!(
            gone, 3,
            "a short batch means the backlog is drained, never that we are waiting for a full one"
        );

        // and: none are left
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
            .fetch_one(&pool)
            .await
            .expect("counting should succeed");
        assert_eq!(left, 0);

        fixture.cleanup().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_sweep_deletes_a_message_that_waited_longer_than_entries_are_kept() {
        // given: an outbox on postgres
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("sweeping").await;
        crate::postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down");

        // and: a message that happened long ago and never was published
        a_message_waiting_since(&pool, OffsetDateTime::now_utc() - Duration::days(91)).await;

        // when: a sweep runs
        let outbox = PostgresOutbox::new(
            pool.clone(),
            Arc::new(FakePublisher::default()),
            Arc::new(SystemClock),
        );
        let (_stopping, mut stopped) = watch::channel(false);
        let gone = swept(&outbox, briskly(), &mut stopped).await;

        // then: it is deleted
        assert_eq!(gone, 1);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
            .fetch_one(&pool)
            .await
            .expect("counting should succeed");
        assert_eq!(left, 0);

        fixture.cleanup().await;
    }

    fn only_when_notified() -> Cadence {
        Cadence {
            deliver_every: std::time::Duration::from_secs(300),
            ..briskly()
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_notification_delivers_long_before_the_next_poll_would() {
        // given: an outbox on postgres
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("nudging").await;
        crate::postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down");

        // and: a relay started on it that polls only every five minutes
        let heard = Arc::new(FakePublisher::default());
        let relay = RelayTask::started(
            Arc::new(PostgresOutbox::new(
                pool.clone(),
                heard.clone(),
                Arc::new(SystemClock),
            )),
            only_when_notified(),
        );

        // when: a message comes to wait a moment later
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        a_waiting_message(&pool).await;

        // then: it is published long before the next poll
        assert!(
            until(|| heard.heard().len() == 1).await,
            "polling is five minutes away, so only the notification can have woken it"
        );

        relay.stop().await;
        fixture.cleanup().await;
    }
}
