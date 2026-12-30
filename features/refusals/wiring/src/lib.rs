use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chores::{Chore, ChoreLeases, InMemoryChoreLeases};
use tombstones::ForgetOldTombstones;

use live::Broadcaster;
use outbox::{InMemoryOutbox, Outbox};
use refusals_catalog::InMemoryRefusalCatalog;
use refusals_core::{RefusalCatalog, RefusalsCore, RefusalsStores};
use refusals_messaging::{
    KeepRefusalsListener, OutboxRedelivering, RememberOperatorsListener, RememberRebuildsListener,
};
use transactions::Transactions;
use wiring::{Context, Feature, Heard, Snapshots, Unprepared, Wired};

const REFUSALS_EACH_BATCH: u64 = 500;

/// Once an hour, forgets the refusals too old to be tried again.
struct ForgetOldRefusals {
    refusals: RefusalsCore,
}

#[async_trait]
impl Chore for ForgetOldRefusals {
    fn named(&self) -> &'static str {
        "forget-old-refusals"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let mut forgotten = 0;

        loop {
            let batch = self.refusals.forget_old(REFUSALS_EACH_BATCH).await?;
            forgotten += batch;
            if batch < REFUSALS_EACH_BATCH {
                return Ok(forgotten);
            }
        }
    }
}

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn RefusalCatalog>,
    pub outbox: Arc<dyn Outbox>,
    pub heard: Heard,
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let broadcaster = Broadcaster::new();
    let telling: Arc<dyn RefusalCatalog> = Arc::new(refusals_rest::TellingRefusals::around(
        ports.catalog.clone(),
        context
            .teller(broadcaster.clone(), messaging::Topic::named("refusals"))
            .await?,
    ));

    let refusals = RefusalsCore::new(
        RefusalsStores {
            transactions: ports.transactions.clone(),
            catalog: telling,
        },
        Arc::new(OutboxRedelivering::new(ports.outbox.clone())),
        ports.heard.access.clone(),
        ports.heard.authorizer(context),
        context.clock.clone(),
    );

    let wired = Wired::serving(refusals_rest::router(
        refusals.clone(),
        context.clock.clone(),
    ))
    .followed_live(vec![refusals_rest::topic(refusals.clone(), broadcaster)])
    .listening(vec![
        Arc::new(hearing.inboxed(KeepRefusalsListener::new(refusals.clone()))),
        Arc::new(hearing.inboxed(RememberOperatorsListener::new(refusals.clone()))),
        Arc::new(hearing.inboxed(RememberRebuildsListener::new(refusals.clone()))),
    ])
    .doing_chores(vec![
        Arc::new(ForgetOldRefusals {
            refusals: refusals.clone(),
        }),
        Arc::new(ForgetOldTombstones::of(
            "forget-old-refusal-tombstones",
            refusals,
            |refusals: RefusalsCore, before, at_most| async move {
                refusals
                    .forget_tombstones_laid_before(before, at_most)
                    .await
            },
            context.clock.clone(),
        )),
        Arc::new(hearing.forgetting("forget-old-refusals-hearings", context.clock.clone())),
    ]);

    Ok(wired)
}

pub struct RefusalFeature;

impl Feature for RefusalFeature {
    const NAME: &'static str = "refusals";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        let catalog = Arc::new(InMemoryRefusalCatalog::new());
        let outbox = Arc::new(InMemoryOutbox::new(
            context.messaging.publisher.clone(),
            context.clock.clone(),
        ));
        wiring::snapshots::join(
            snapshots,
            &format!("{}/catalog", Self::NAME),
            catalog.clone(),
        )?;
        wiring::snapshots::join(snapshots, &format!("{}/outbox", Self::NAME), outbox.clone())?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            transactions: Arc::new(wiring::snapshots::transactions(snapshots)),
            catalog,
            outbox,
            heard: Heard::in_memory(Self::NAME, context, snapshots).await?,
        })
    }

    #[cfg(feature = "postgres")]
    async fn on_postgres(
        pool: sqlx::PgPool,
        context: &Context,
    ) -> Result<Ports, wiring::Unprepared> {
        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            transactions: Arc::new(transactions::PostgresTransactions::new(pool.clone())),
            catalog: Arc::new(refusals_catalog::PostgresRefusalCatalog::new(pool.clone())),
            outbox: Arc::new(outbox::PostgresOutbox::new(
                pool.clone(),
                context.messaging.publisher.clone(),
                context.clock.clone(),
            )),
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            refusals_catalog::postgres::migrations(),
            outbox::postgres::migrations(),
        ]
        .into_iter()
        .chain(Heard::postgres_migrations())
        .collect()
    }

    #[cfg(feature = "sqlite")]
    async fn on_sqlite(
        pool: sqlx::SqlitePool,
        context: &Context,
    ) -> Result<Ports, wiring::Unprepared> {
        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            transactions: Arc::new(transactions::SqliteTransactions::new(pool.clone())),
            catalog: Arc::new(refusals_catalog::SqliteRefusalCatalog::new(pool.clone())),
            outbox: Arc::new(outbox::SqliteOutbox::new(
                pool.clone(),
                context.messaging.publisher.clone(),
                context.clock.clone(),
            )),
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            refusals_catalog::sqlite::migrations(),
            outbox::sqlite::migrations(),
        ]
        .into_iter()
        .chain(Heard::sqlite_migrations())
        .collect()
    }

    fn chore_leases(ports: &Ports) -> Arc<dyn ChoreLeases> {
        ports.chore_leases.clone()
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    async fn wire(ports: &Ports, context: &Context) -> Result<Wired, wiring::Unprepared> {
        wire(ports, context).await
    }
}

#[cfg(test)]
mod tests {
    use clock::FixedClock;
    use messaging::{FakePublisher, ListenerName, Message, RoutingKey};
    use refusals_core::{GivenUp, RefusalFilter, RefusalId, RefusalsError};
    use serde_json::json;
    use time::OffsetDateTime;
    use time::macros::datetime;
    use wiring::Messaging;
    use wiring::Secrets;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-21 12:00 UTC);

    fn given_up(routing: &str, occurred_at: OffsetDateTime) -> GivenUp {
        GivenUp {
            listener: ListenerName::parse("catalogue-idea").expect("a plain name"),
            message: Message::opening(
                RoutingKey::parse(routing).expect("a plain key"),
                json!({ "email": "ada@example.com" }),
                occurred_at,
            ),
            attempts: 5,
            why: "the catalog is gone".to_owned(),
            at: occurred_at,
        }
    }

    #[tokio::test]
    async fn refusals_too_old_to_try_again_are_forgotten_every_hour() {
        // given: the refusals wired in memory
        let context = Context {
            clock: Arc::new(FixedClock::new(NOW)),
            messaging: Messaging::in_process(Arc::new(FakePublisher::default())),
            with_accounts: false,
            secrets: Secrets::drawn(),
        };
        let ports = RefusalFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        // and: an old refusal acknowledged, an old one not, one nobody acknowledged for long, and a recent one
        let old = NOW - refusals_core::RETRIABLE_FOR - time::Duration::DAY;
        let long_ago = NOW - refusals_core::UNACKNOWLEDGED_KEPT_FOR - time::Duration::DAY;
        transactions::retrying!(&*ports.transactions, |transaction| {
            for (id, routing, occurred_at) in [
                (1, "idea.captured", old),
                (2, "idea.retitled", old),
                (3, "idea.deleted", NOW),
                (4, "idea.restored", long_ago),
            ] {
                ports
                    .catalog
                    .keep(
                        transaction,
                        RefusalId::generate(occurred_at + time::Duration::seconds(id)),
                        &given_up(routing, occurred_at),
                    )
                    .await?;
            }

            Ok::<_, RefusalsError>(())
        })
        .expect("keeping the refusals should succeed");
        let acknowledged = ports
            .catalog
            .found(&RefusalFilter::default(), NOW, 10)
            .await
            .expect("finding should succeed")
            .refusals
            .into_iter()
            .find(|refusal| refusal.message.routing.to_string() == "idea.captured")
            .expect("the first is kept")
            .id;
        transactions::retrying!(&*ports.transactions, |transaction| {
            ports
                .catalog
                .acknowledge(transaction, acknowledged, NOW)
                .await?;

            Ok::<_, RefusalsError>(())
        })
        .expect("acknowledging should succeed");

        // when: the chore forgetting old refusals is carried out
        let chores = wire(&ports, &context)
            .await
            .expect("the feature should be wired")
            .chores;
        let chore = chores
            .iter()
            .find(|chore| chore.named() == "forget-old-refusals")
            .expect("the refusals forget what is old");
        let forgotten = chore.carry_out().await.expect("forgetting should succeed");

        // then: the old acknowledged one is gone, the old one not acknowledged keeps only that it happened
        // and: the one nobody acknowledged for long is gone whole
        assert_eq!(chore.every(), Duration::from_secs(60 * 60));
        assert_eq!(forgotten, 4);
        let mut left: Vec<(String, serde_json::Value)> = ports
            .catalog
            .found(
                &RefusalFilter {
                    listener: None,
                    acknowledged_too: true,
                },
                NOW,
                10,
            )
            .await
            .expect("finding should succeed")
            .refusals
            .into_iter()
            .map(|refusal| (refusal.message.routing.to_string(), refusal.message.payload))
            .collect();
        left.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            left,
            vec![
                (
                    "idea.deleted".to_owned(),
                    json!({ "email": "ada@example.com" })
                ),
                ("idea.retitled".to_owned(), serde_json::Value::Null),
            ]
        );
    }
}
