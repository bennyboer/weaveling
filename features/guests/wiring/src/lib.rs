use std::sync::Arc;

use outbox::Outbox;
use wiring::{Context, Feature, Wired};

/// What the feature keeps; nothing yet, as its routes answer from memory until `Link` is built.
// TODO G2: the event store, the links' list, the inbox and the outbox.
pub struct Ports;

pub struct GuestsFeature;

impl Feature for GuestsFeature {
    const NAME: &'static str = "guests";

    type Ports = Ports;

    fn in_memory(_context: &Context) -> Ports {
        Ports
    }

    #[cfg(feature = "postgres")]
    fn on_postgres(_pool: sqlx::PgPool, _context: &Context) -> Result<Ports, wiring::Unprepared> {
        Ok(Ports)
    }

    #[cfg(feature = "sqlite")]
    fn on_sqlite(_pool: sqlx::SqlitePool, _context: &Context) -> Result<Ports, wiring::Unprepared> {
        Ok(Ports)
    }

    fn outbox(_ports: &Ports) -> Option<Arc<dyn Outbox>> {
        None
    }

    fn wire(_ports: &Ports, context: &Context) -> Wired {
        Wired::serving(guests_rest::router(context.clock.clone()))
    }
}
