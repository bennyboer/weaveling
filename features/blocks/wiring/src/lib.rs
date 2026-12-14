use std::sync::Arc;

use blocks_catalog::{InMemoryBlockCatalog, InMemoryKnownProjects};
use blocks_core::{BlockCatalog, BlockEvent, BlocksCore, KnownProjects};
use blocks_messaging::{
    ForgetBlocksOfTheGoneListener, ForgetDeletedAccountsListener, RememberProjectsListener,
};
use chores::ForgetOldTombstones;
use eventsourcing::EventStore;
use inbox::{Hearing, InMemoryInbox, Inbox};
use outbox::Outbox;
use registry::{InMemoryRegistry, Registry};
use transacting::Transactions;
use wiring::{Context, EventSourced, Feature, Wired};

pub struct Ports {
    pub events: Arc<dyn EventStore<BlockEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn BlockCatalog>,
    pub projects: Arc<dyn KnownProjects>,
    pub registry: Arc<dyn Registry>,
    pub inbox: Arc<dyn Inbox>,
    pub outbox: Arc<dyn Outbox>,
}

pub fn core(ports: &Ports, context: &Context) -> BlocksCore {
    BlocksCore::new(
        ports.events.clone(),
        ports.transactions.clone(),
        ports.registry.clone(),
        ports.catalog.clone(),
        ports.projects.clone(),
        context.clock.clone(),
    )
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = Hearing::new(ports.transactions.clone(), ports.inbox.clone());
    let blocks = core(ports, context);
    let remember_projects = hearing.inboxed(RememberProjectsListener::new(
        blocks.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let forget_deleted_accounts = hearing.inboxed(ForgetDeletedAccountsListener::new(
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let sweep = ForgetBlocksOfTheGoneListener::new(blocks.clone());

    // TODO G13b3c: the routes for real, served from here rather than mounted by the service
    Wired::serving(blocks_rest::router())
        .listening(vec![
            Arc::new(remember_projects),
            Arc::new(forget_deleted_accounts),
            Arc::new(sweep),
        ])
        .doing_chores(vec![
            Arc::new(ForgetOldTombstones::new(
                "forget-old-blocks-tombstones",
                chores::tombstones_by({
                    let blocks = blocks.clone();
                    move |before, at_most| {
                        let blocks = blocks.clone();
                        async move { blocks.forget_tombstones_laid_before(before, at_most).await }
                    }
                }),
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-blocks-hearings", context.clock.clone())),
        ])
}

/// The catalogs kept in memory on every backend for now.
// TODO G13b4: the catalogs on PostgreSQL and SQLite
fn catalogs() -> (Arc<dyn BlockCatalog>, Arc<dyn KnownProjects>) {
    (
        Arc::new(InMemoryBlockCatalog::new()),
        Arc::new(InMemoryKnownProjects::new()),
    )
}

pub struct BlockFeature;

impl Feature for BlockFeature {
    const NAME: &'static str = "blocks";

    type Ports = Ports;

    fn in_memory(context: &Context) -> Ports {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::in_memory(blocks_messaging::message_for, context);
        let (catalog, projects) = crate::catalogs();

        Ports {
            events,
            transactions,
            catalog,
            projects,
            registry: Arc::new(InMemoryRegistry::new()),
            inbox: Arc::new(InMemoryInbox::new(context.clock.clone())),
            outbox,
        }
    }

    #[cfg(feature = "postgres")]
    fn on_postgres(pool: sqlx::PgPool, context: &Context) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_postgres(
            &pool,
            blocks_store::codec(),
            blocks_messaging::message_for,
            context,
        );
        let (catalog, projects) = crate::catalogs();

        Ok(Ports {
            events,
            transactions,
            catalog,
            projects,
            registry: Arc::new(registry::PostgresRegistry::new(pool)),
            inbox: Arc::new(inbox::PostgresInbox::new(context.clock.clone())),
            outbox,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            registry::postgres::migrations(),
            inbox::postgres::migrations(),
        ]
    }

    #[cfg(feature = "sqlite")]
    fn on_sqlite(pool: sqlx::SqlitePool, context: &Context) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_sqlite(
            &pool,
            blocks_store::codec(),
            blocks_messaging::message_for,
            context,
        );
        let (catalog, projects) = crate::catalogs();

        Ok(Ports {
            events,
            transactions,
            catalog,
            projects,
            registry: Arc::new(registry::SqliteRegistry::new(pool)),
            inbox: Arc::new(inbox::SqliteInbox::new(context.clock.clone())),
            outbox,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            registry::sqlite::migrations(),
            inbox::sqlite::migrations(),
        ]
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    fn wire(ports: &Ports, context: &Context) -> Wired {
        wire(ports, context)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blocks_core::ProjectLink;
    use chores::TOMBSTONES_KEPT_FOR;
    use clock::FixedClock;
    use messaging::{InMemoryDeliveries, InProcessDispatcher};
    use time::{Duration, OffsetDateTime};

    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    fn a_context() -> Context {
        Context {
            with_accounts: true,
            clock: Arc::new(FixedClock::new(
                NOW + TOMBSTONES_KEPT_FOR + Duration::SECOND,
            )),
            publisher: Arc::new(InProcessDispatcher::queueing_to(Arc::new(
                InMemoryDeliveries::new(),
            ))),
        }
    }

    #[tokio::test]
    async fn the_feature_hears_projects_and_deleted_accounts_and_sweeps_their_blocks() {
        // given: the wired feature
        let context = a_context();
        let ports = BlockFeature::in_memory(&context);
        let wired = BlockFeature::wire(&ports, &context);

        // then: it listens to remember projects, to forget deleted accounts, and to sweep
        let mut named: Vec<String> = wired
            .listeners
            .iter()
            .map(|listener| listener.named().as_str().to_owned())
            .collect();
        named.sort();
        assert_eq!(
            named,
            vec![
                "blocks-forget-deleted-accounts",
                "blocks-remember-projects",
                "forget-blocks-of-the-gone",
            ]
        );
    }

    #[tokio::test]
    async fn the_feature_forgets_its_old_tombstones_and_hearings_as_chores() {
        // given: the wired feature with a tombstone past keeping and one not
        let context = a_context();
        let ports = BlockFeature::in_memory(&context);
        let wired = BlockFeature::wire(&ports, &context);
        for (project, laid) in [
            ("project_long_gone", NOW),
            ("project_just_gone", NOW + Duration::SECOND),
        ] {
            crate::core(&ports, &context)
                .lay_project_tombstone(None, &ProjectLink::from(project), laid)
                .await
                .expect("laying a tombstone should succeed");
        }

        // when: its chores are taken
        let [chore, hearings] = wired.chores.as_slice() else {
            panic!("the feature hands over two chores");
        };

        // then: one forgets old hearings
        assert_eq!(hearings.named(), "forget-old-blocks-hearings");
        // and: one forgets the tombstones past keeping
        assert_eq!(chore.named(), "forget-old-blocks-tombstones");
        assert_eq!(
            chore
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            1,
            "only the long gone one's"
        );
    }
}
