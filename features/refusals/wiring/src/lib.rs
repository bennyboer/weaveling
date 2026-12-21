use std::sync::Arc;

use live::Broadcaster;
use outbox::Outbox;
use refusals_catalog::InMemoryRefusalCatalog;
use refusals_core::{RefusalCatalog, RefusalsCore, RefusalsStores};
use transacting::{InMemoryTransactions, Transactions};
use wiring::{Context, Feature, Wired};

pub struct Ports {
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn RefusalCatalog>,
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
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
        context.clock.clone(),
    );

    Wired::serving(refusals_rest::router(
        refusals.clone(),
        context.clock.clone(),
    ))
    .followed_live(vec![refusals_rest::topic(refusals, broadcaster)])
}

pub struct RefusalFeature;

impl Feature for RefusalFeature {
    const NAME: &'static str = "refusals";

    type Ports = Ports;

    fn in_memory(_context: &Context) -> Ports {
        Ports {
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemoryRefusalCatalog::new()),
        }
    }

    #[cfg(feature = "postgres")]
    fn on_postgres(pool: sqlx::PgPool, _context: &Context) -> Result<Ports, wiring::Unprepared> {
        Ok(Ports {
            transactions: Arc::new(transacting::PostgresTransactions::new(pool.clone())),
            catalog: Arc::new(refusals_catalog::PostgresRefusalCatalog::new(pool)),
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![refusals_catalog::postgres::migrations()]
    }

    #[cfg(feature = "sqlite")]
    fn on_sqlite(pool: sqlx::SqlitePool, _context: &Context) -> Result<Ports, wiring::Unprepared> {
        Ok(Ports {
            transactions: Arc::new(transacting::SqliteTransactions::new(pool.clone())),
            catalog: Arc::new(refusals_catalog::SqliteRefusalCatalog::new(pool)),
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![refusals_catalog::sqlite::migrations()]
    }

    fn outbox(_ports: &Ports) -> Option<Arc<dyn Outbox>> {
        None
    }

    fn wire(ports: &Ports, context: &Context) -> Wired {
        wire(ports, context)
    }
}
