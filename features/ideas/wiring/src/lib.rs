use std::sync::Arc;

use chores::{ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, ForgetEndedStreams};
use ideas_catalog::InMemoryIdeaCatalog;
use ideas_core::{IdeaCatalog, IdeaEvent, IdeaStores, IdeasCore, Remembered};
use ideas_messaging::{
    BroadcastIdeaChangesListener, CatalogueIdeasListener, DeleteOnProjectDeletedListener,
    IdeaCatalogRebuild, RememberRolesListener, RememberStandingListener,
};
use live::Broadcaster;
use outbox::Outbox;
use projects_support::{InMemoryKnownProjects, KnownProjects};
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use trash_keeping::{InMemoryTrash, PurgeTheTrash, Trash};
use wiring::{Context, EventSourced, Feature, Heard, Snapshots, Wired};

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub events: Arc<dyn EventStore<IdeaEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn IdeaCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub trash: Arc<dyn Trash>,
    pub projects: Arc<dyn KnownProjects>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its lists stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
}

pub fn core(ports: &Ports, context: &Context) -> IdeasCore {
    IdeasCore::new(
        IdeaStores {
            store: ports.events.clone(),
            transactions: ports.transactions.clone(),
            catalog: ports.catalog.clone(),
            tombstones: ports.tombstones.clone(),
            trash: ports.trash.clone(),
        },
        Remembered {
            projects: ports.projects.clone(),
            access: ports.heard.access.clone(),
        },
        ports.heard.authorizer(context),
        context.clock.clone(),
    )
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let ideas = core(ports, context);
    let sweep = DeleteOnProjectDeletedListener::new(
        ideas.clone(),
        context.messaging.publisher.clone(),
        context.clock.clone(),
    );

    let rebuild_lists = RebuildLists::of(
        "rebuild-idea-lists",
        IdeaFeature::NAME,
        vec![Arc::new(IdeaCatalogRebuild::new(ideas.clone()))],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );
    let start_rebuilds = rebuild_lists.on_request("start-idea-rebuilds");

    let broadcaster = Broadcaster::new();
    let broadcast = BroadcastIdeaChangesListener::new(
        ideas.clone(),
        broadcaster.clone(),
        ideas_rest::IdeaChanges,
    );

    Wired::serving(ideas_rest::router(ideas.clone()))
        .followed_live(vec![ideas_rest::topic(ideas.clone(), broadcaster)])
        .listening(vec![
            Arc::new(broadcast),
            Arc::new(hearing.inboxed(CatalogueIdeasListener::new(ideas.clone()))),
            Arc::new(hearing.inboxed(RememberRolesListener::new(ideas.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(ideas.clone()))),
            Arc::new(start_rebuilds),
            Arc::new(sweep),
        ])
        .doing_chores(vec![
            Arc::new(PurgeTheTrash::new(
                "purge-the-ideas-trash",
                ports.trash.clone(),
                Arc::new(ideas.clone()),
                context.clock.clone(),
            )),
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-ideas",
                ideas.clone(),
                |ideas: IdeasCore, before, at_most| async move {
                    ideas.forget_ended_ideas(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-idea-tombstones",
                ideas.clone(),
                |ideas: IdeasCore, before, at_most| async move {
                    ideas.forget_tombstones_laid_before(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-idea-hearings", context.clock.clone())),
            Arc::new(rebuild_lists),
        ])
}

pub struct IdeaFeature;

impl Feature for IdeaFeature {
    const NAME: &'static str = "ideas";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::in_memory(
            Self::NAME,
            ideas_store::codec(),
            ideas_messaging::message_for,
            context,
            snapshots,
        )?;
        let tombstones = InMemoryTombstones::new();
        let catalog = Arc::new(InMemoryIdeaCatalog::new(tombstones.clone()));
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let tombstones = Arc::new(tombstones);
        let trash = Arc::new(InMemoryTrash::new());
        wiring::snapshots::join(
            snapshots,
            &format!("{}/catalog", Self::NAME),
            catalog.clone(),
        )?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/projects", Self::NAME),
            projects.clone(),
        )?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/tombstones", Self::NAME),
            tombstones.clone(),
        )?;
        wiring::snapshots::join(snapshots, &format!("{}/trash", Self::NAME), trash.clone())?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            transactions,
            catalog,
            projects,
            tombstones,
            trash,
            heard: Heard::in_memory(Self::NAME, context, snapshots).await?,
            outbox,
            rebuilds: Arc::new(InMemoryRebuildRuns::new()),
        })
    }

    #[cfg(feature = "postgres")]
    async fn on_postgres(
        pool: sqlx::PgPool,
        context: &Context,
    ) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_postgres(
            &pool,
            ideas_store::codec(),
            ideas_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(ideas_catalog::PostgresIdeaCatalog::new(pool.clone())),
            projects: Arc::new(projects_support::PostgresKnownProjects::new(pool.clone())),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            trash: Arc::new(trash_keeping::PostgresTrash::new(pool.clone())),
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            outbox,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            ideas_catalog::postgres::migrations(),
            projects_support::postgres::migrations(),
            tombstones::postgres::migrations(),
            trash_keeping::postgres::migrations(),
            rebuilds_support::postgres::migrations(),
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
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_sqlite(
            &pool,
            ideas_store::codec(),
            ideas_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(ideas_catalog::SqliteIdeaCatalog::new(pool.clone())),
            projects: Arc::new(projects_support::SqliteKnownProjects::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            trash: Arc::new(trash_keeping::SqliteTrash::new(pool.clone())),
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            outbox,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            ideas_catalog::sqlite::migrations(),
            projects_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            trash_keeping::sqlite::migrations(),
            rebuilds_support::sqlite::migrations(),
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
        Ok(wire(ports, context))
    }
}
