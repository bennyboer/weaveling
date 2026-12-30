use std::sync::Arc;

use chores::{ChoreLeases, InMemoryChoreLeases};
use live::Broadcaster;
use outbox::{InMemoryOutbox, Outbox};
use rebuilds_catalog::InMemoryRebuildCatalog;
use rebuilds_core::{RebuildCatalog, RebuildsCore, RebuildsStores};
use rebuilds_messaging::{KeepListRebuildsListener, OutboxAsking, RememberOperatorsListener};
use tombstones::ForgetOldTombstones;
use transactions::Transactions;
use wiring::{Context, Feature, Heard, Snapshots, Unprepared, Wired};

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn RebuildCatalog>,
    pub outbox: Arc<dyn Outbox>,
    pub heard: Heard,
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let broadcaster = Broadcaster::new();
    let telling: Arc<dyn RebuildCatalog> = Arc::new(rebuilds_rest::TellingRebuilds::around(
        ports.catalog.clone(),
        context
            .teller(broadcaster.clone(), messaging::Topic::named("rebuilds"))
            .await?,
    ));

    let rebuilds = RebuildsCore::new(
        RebuildsStores {
            transactions: ports.transactions.clone(),
            catalog: telling,
            asking: Arc::new(OutboxAsking::new(ports.outbox.clone())),
        },
        ports.heard.access.clone(),
        ports.heard.authorizer(context),
        context.clock.clone(),
    );

    let wired = Wired::serving(rebuilds_rest::router(rebuilds.clone()))
        .followed_live(vec![rebuilds_rest::topic(rebuilds.clone(), broadcaster)])
        .listening(vec![
            Arc::new(hearing.inboxed(KeepListRebuildsListener::new(rebuilds.clone()))),
            Arc::new(hearing.inboxed(RememberOperatorsListener::new(rebuilds.clone()))),
        ])
        .doing_chores(vec![
            Arc::new(ForgetOldTombstones::of(
                "forget-old-rebuild-tombstones",
                rebuilds,
                |rebuilds: RebuildsCore, before, at_most| async move {
                    rebuilds
                        .forget_tombstones_laid_before(before, at_most)
                        .await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-rebuilds-hearings", context.clock.clone())),
        ]);

    Ok(wired)
}

pub struct RebuildFeature;

impl Feature for RebuildFeature {
    const NAME: &'static str = "rebuilds";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        let outbox = Arc::new(InMemoryOutbox::new(
            context.messaging.publisher.clone(),
            context.clock.clone(),
        ));
        wiring::snapshots::join(snapshots, &format!("{}/outbox", Self::NAME), outbox.clone())?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            transactions: Arc::new(wiring::snapshots::transactions(snapshots)),
            catalog: Arc::new(InMemoryRebuildCatalog::new()),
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
            catalog: Arc::new(rebuilds_catalog::PostgresRebuildCatalog::new(pool.clone())),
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
            rebuilds_catalog::postgres::migrations(),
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
            catalog: Arc::new(rebuilds_catalog::SqliteRebuildCatalog::new(pool.clone())),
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
            rebuilds_catalog::sqlite::migrations(),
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
