use std::sync::Arc;

use live::Broadcaster;
use outbox::{InMemoryOutbox, Outbox};
use refusals_catalog::InMemoryRefusalCatalog;
use refusals_core::{RefusalCatalog, RefusalsCore, RefusalsStores};
use refusals_messaging::{KeepRefusalsListener, OutboxRedelivering, RememberOperatorsListener};
use transacting::{InMemoryTransactions, Transactions};
use wiring::{Context, Feature, Heard, Wired};

pub struct Ports {
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn RefusalCatalog>,
    pub outbox: Arc<dyn Outbox>,
    pub heard: Heard,
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let broadcaster = Broadcaster::new();
    let telling: Arc<dyn RefusalCatalog> = Arc::new(refusals_rest::TellingRefusals::around(
        ports.catalog.clone(),
        broadcaster.clone(),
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

    Wired::serving(refusals_rest::router(
        refusals.clone(),
        context.clock.clone(),
    ))
    .followed_live(vec![refusals_rest::topic(refusals.clone(), broadcaster)])
    .listening(vec![
        Arc::new(KeepRefusalsListener::new(refusals.clone())),
        Arc::new(hearing.inboxed(RememberOperatorsListener::new(refusals))),
    ])
    .doing_chores(vec![Arc::new(
        hearing.forgetting("forget-old-refusals-hearings", context.clock.clone()),
    )])
}

pub struct RefusalFeature;

impl Feature for RefusalFeature {
    const NAME: &'static str = "refusals";

    type Ports = Ports;

    fn in_memory(context: &Context) -> Ports {
        Ports {
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemoryRefusalCatalog::new()),
            outbox: Arc::new(InMemoryOutbox::new(
                context.publisher.clone(),
                context.clock.clone(),
            )),
            heard: Heard::in_memory(context),
        }
    }

    #[cfg(feature = "postgres")]
    fn on_postgres(pool: sqlx::PgPool, context: &Context) -> Result<Ports, wiring::Unprepared> {
        Ok(Ports {
            transactions: Arc::new(transacting::PostgresTransactions::new(pool.clone())),
            catalog: Arc::new(refusals_catalog::PostgresRefusalCatalog::new(pool.clone())),
            outbox: Arc::new(outbox::PostgresOutbox::new(
                pool.clone(),
                context.publisher.clone(),
                context.clock.clone(),
            )),
            heard: Heard::on_postgres(&pool, context),
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            refusals_catalog::postgres::migrations(),
            outbox::postgres::migrations(),
        ]
        .into_iter()
        .chain(Heard::postgres_migrations())
        .collect()
    }

    #[cfg(feature = "sqlite")]
    fn on_sqlite(pool: sqlx::SqlitePool, context: &Context) -> Result<Ports, wiring::Unprepared> {
        Ok(Ports {
            transactions: Arc::new(transacting::SqliteTransactions::new(pool.clone())),
            catalog: Arc::new(refusals_catalog::SqliteRefusalCatalog::new(pool.clone())),
            outbox: Arc::new(outbox::SqliteOutbox::new(
                pool.clone(),
                context.publisher.clone(),
                context.clock.clone(),
            )),
            heard: Heard::on_sqlite(&pool, context),
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            refusals_catalog::sqlite::migrations(),
            outbox::sqlite::migrations(),
        ]
        .into_iter()
        .chain(Heard::sqlite_migrations())
        .collect()
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    fn wire(ports: &Ports, context: &Context) -> Wired {
        wire(ports, context)
    }
}
