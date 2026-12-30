use std::sync::Arc;

use authorizing::{AllowingEverything, Authorizer};
use chores::{ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, ForgetEndedStreams};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimit, Throttles};
use live::{BroadcastChangesListener, Broadcaster};
use outbox::Outbox;
use projects_catalog::InMemoryProjectCatalog;
use projects_contract::EVERY_PROJECT;
use projects_core::{ProjectCatalog, ProjectEvent, ProjectStores, ProjectsCore};
use projects_messaging::{
    CatalogueProjectsListener, DeleteAbandonedProjectListener, ProjectCatalogRebuild,
    ProjectRestatement, RememberRolesListener, RememberStandingListener,
};
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use trash_keeping::{InMemoryTrash, PurgeTheTrash, Trash};
use wiring::{Context, EventSourced, Feature, Heard, Snapshots, Wired};

pub const LIVE: &str = "broadcast-project-changes";

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub events: Arc<dyn EventStore<ProjectEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn ProjectCatalog>,
    pub trash: Arc<dyn Trash>,
    pub tombstones: Arc<dyn Tombstones>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its lists and the restatement of the projects stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
    pub throttles: Arc<dyn Throttles>,
    /// How many projects one account may start in each stretch of time.
    pub starting_projects: RateLimit,
    /// How many projects one account may hold.
    pub projects_each_account: usize,
}

pub fn core(ports: &Ports, context: &Context) -> ProjectsCore {
    let authorizer: Arc<dyn Authorizer> = if context.with_accounts {
        Arc::new(ports.heard.access.clone())
    } else {
        Arc::new(AllowingEverything)
    };

    ProjectsCore::new(
        ProjectStores {
            store: ports.events.clone(),
            transactions: ports.transactions.clone(),
            catalog: ports.catalog.clone(),
            trash: ports.trash.clone(),
            tombstones: ports.tombstones.clone(),
            throttles: ports.throttles.clone(),
        },
        ports.heard.access.clone(),
        authorizer,
        context.clock.clone(),
    )
    .limiting_starting(ports.starting_projects)
    .keeping_projects_each_account(ports.projects_each_account)
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let projects = core(ports, context);

    let broadcaster = Broadcaster::new();
    let broadcast =
        BroadcastChangesListener::new(LIVE, EVERY_PROJECT, broadcaster.clone(), |published| {
            vec![
                projects_rest::ProjectChanges::Listed,
                projects_rest::ProjectChanges::Of(published.aggregate.id.clone()),
            ]
        });

    let rebuild_lists = RebuildLists::of(
        "rebuild-project-lists",
        ProjectFeature::NAME,
        vec![
            Arc::new(ProjectCatalogRebuild::new(projects.clone())),
            Arc::new(ProjectRestatement::new(
                projects.clone(),
                ports.outbox.clone(),
                ports.transactions.clone(),
                context.clock.clone(),
            )),
        ],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );
    let start_rebuilds = rebuild_lists.on_request("start-project-rebuilds");

    Wired::serving(projects_rest::router(projects.clone()))
        .followed_live(vec![Arc::new(projects_rest::ProjectsTopic::new(
            projects.clone(),
            broadcaster,
        ))])
        .listening(vec![
            Arc::new(broadcast),
            Arc::new(hearing.inboxed(CatalogueProjectsListener::new(projects.clone()))),
            Arc::new(hearing.inboxed(DeleteAbandonedProjectListener::new(projects.clone()))),
            Arc::new(hearing.inboxed(RememberRolesListener::new(projects.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(projects.clone()))),
            Arc::new(start_rebuilds),
        ])
        .doing_chores(vec![
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-projects",
                projects.clone(),
                |projects: ProjectsCore, before, at_most| async move {
                    projects.forget_ended_projects(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(PurgeTheTrash::new(
                "purge-the-projects-trash",
                ports.trash.clone(),
                Arc::new(projects.clone()),
                context.clock.clone(),
            )),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-project-tombstones",
                projects.clone(),
                |projects: ProjectsCore, before, at_most| async move {
                    projects
                        .forget_tombstones_laid_before(before, at_most)
                        .await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-project-hearings", context.clock.clone())),
            Arc::new(ForgetOldTries::new(
                "forget-old-project-tries",
                ports.throttles.clone(),
                context.clock.clone(),
            )),
            Arc::new(rebuild_lists),
        ])
}

pub struct ProjectFeature;

impl Feature for ProjectFeature {
    const NAME: &'static str = "projects";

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
            projects_store::codec(),
            projects_messaging::message_for,
            context,
            snapshots,
        )?;

        let tombstones = InMemoryTombstones::new();
        let catalog = Arc::new(InMemoryProjectCatalog::new(tombstones.clone()));
        let trash = Arc::new(InMemoryTrash::new());
        let tombstones = Arc::new(tombstones);
        wiring::snapshots::join(
            snapshots,
            &format!("{}/catalog", Self::NAME),
            catalog.clone(),
        )?;
        wiring::snapshots::join(snapshots, &format!("{}/trash", Self::NAME), trash.clone())?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/tombstones", Self::NAME),
            tombstones.clone(),
        )?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            transactions,
            catalog,
            trash,
            tombstones,
            heard: Heard::in_memory(Self::NAME, context, snapshots).await?,
            outbox,
            rebuilds: Arc::new(InMemoryRebuildRuns::new()),
            throttles: Arc::new(InMemoryThrottles::default()),
            starting_projects: projects_core::STARTING_PROJECTS_ALLOWED,
            projects_each_account: projects_core::PROJECTS_PER_ACCOUNT.most(),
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
            projects_store::codec(),
            projects_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(projects_catalog::PostgresProjectCatalog::new(pool.clone())),
            trash: Arc::new(trash_keeping::PostgresTrash::new(pool.clone())),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
            outbox,
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            throttles: Arc::new(limits::PostgresThrottles::new(pool)),
            starting_projects: projects_core::STARTING_PROJECTS_ALLOWED,
            projects_each_account: projects_core::PROJECTS_PER_ACCOUNT.most(),
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            projects_catalog::postgres::migrations(),
            limits::postgres::migrations(),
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
            projects_store::codec(),
            projects_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(projects_catalog::SqliteProjectCatalog::new(pool.clone())),
            trash: Arc::new(trash_keeping::SqliteTrash::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
            outbox,
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            throttles: Arc::new(limits::SqliteThrottles::new(pool)),
            starting_projects: projects_core::STARTING_PROJECTS_ALLOWED,
            projects_each_account: projects_core::PROJECTS_PER_ACCOUNT.most(),
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            projects_catalog::sqlite::migrations(),
            limits::sqlite::migrations(),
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
