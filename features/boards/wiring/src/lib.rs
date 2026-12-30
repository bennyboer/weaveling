use std::sync::Arc;

use belongings::{Belongings, InMemoryBelongings};
use boards_catalog::InMemoryBoardCatalog;
use boards_contract::EVERY_BOARD;
use boards_core::{BoardCatalog, BoardEvent, BoardStores, BoardsCore, Remembered};
use boards_messaging::{
    BoardCatalogRebuild, CatalogueBoardsListener, DiscardBoardsOnProjectDeletedListener,
    LetGoOfDeletedIdeaListener, LetGoOfGoneIdeasListener, ProjectPinnedIdeasListener,
    RememberDeletedProjectsListener, RememberProjectsOfIdeasListener, RememberRolesListener,
    RememberStandingListener, UnpinOnDeleteListener,
};
use chores::{ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, ForgetEndedStreams};
use live::{BroadcastChangesListener, Broadcaster};
use outbox::Outbox;
use projects_support::{InMemoryKnownProjects, KnownProjects};
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores};
use registry::{InMemoryRegistry, Registry};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use wiring::{Context, EventSourced, Feature, Heard, Snapshots, Wired};

pub const LIVE: &str = "broadcast-board-changes";

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub events: Arc<dyn EventStore<BoardEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn BoardCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub registry: Arc<dyn Registry>,
    pub belongings: Arc<dyn Belongings>,
    pub projects: Arc<dyn KnownProjects>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its lists stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
}

pub fn core(ports: &Ports, context: &Context) -> BoardsCore {
    BoardsCore::new(
        BoardStores {
            store: ports.events.clone(),
            transactions: ports.transactions.clone(),
            catalog: ports.catalog.clone(),
            tombstones: ports.tombstones.clone(),
            registry: ports.registry.clone(),
        },
        Remembered {
            belongings: ports.belongings.clone(),
            projects: ports.projects.clone(),
            access: ports.heard.access.clone(),
        },
        ports.heard.authorizer(context),
        context.clock.clone(),
    )
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let boards = core(ports, context);
    let catalogue = hearing.inboxed(CatalogueBoardsListener::new(boards.clone()));
    let index = hearing.inboxed(ProjectPinnedIdeasListener::new(
        boards.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let unpin_deleted_ideas = hearing.inboxed(UnpinOnDeleteListener::new(
        boards.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let let_go_everywhere = hearing.inboxed(LetGoOfDeletedIdeaListener::new(boards.clone()));
    let let_go_of_the_gone = hearing.inboxed(LetGoOfGoneIdeasListener::new(boards.clone()));
    let remember_projects_of_ideas =
        hearing.inboxed(RememberProjectsOfIdeasListener::new(boards.clone()));
    let remember_deleted_projects = hearing.inboxed(RememberDeletedProjectsListener::new(
        boards.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let remember_roles = hearing.inboxed(RememberRolesListener::new(boards.clone()));
    let remember_standing = hearing.inboxed(RememberStandingListener::new(boards.clone()));
    let sweep = DiscardBoardsOnProjectDeletedListener::new(boards.clone());
    let rebuild_lists = RebuildLists::of(
        "rebuild-board-lists",
        BoardFeature::NAME,
        vec![Arc::new(BoardCatalogRebuild::new(boards.clone()))],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );
    let start_rebuilds = rebuild_lists.on_request("start-board-rebuilds");
    let broadcaster = Broadcaster::new();
    let broadcast =
        BroadcastChangesListener::new(LIVE, EVERY_BOARD, broadcaster.clone(), |published| {
            vec![boards_rest::BoardChanges(published.aggregate.id.clone())]
        });

    Wired::serving(boards_rest::router(boards.clone()))
        .followed_live(vec![Arc::new(boards_rest::BoardsTopic::new(
            boards.clone(),
            broadcaster,
        ))])
        .listening(vec![
            Arc::new(broadcast),
            Arc::new(catalogue),
            Arc::new(index),
            Arc::new(unpin_deleted_ideas),
            Arc::new(let_go_everywhere),
            Arc::new(let_go_of_the_gone),
            Arc::new(remember_projects_of_ideas),
            Arc::new(remember_deleted_projects),
            Arc::new(remember_roles),
            Arc::new(remember_standing),
            Arc::new(start_rebuilds),
            Arc::new(sweep),
        ])
        .doing_chores(vec![
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-boards",
                boards.clone(),
                |boards: BoardsCore, before, at_most| async move {
                    boards.forget_ended_boards(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-board-tombstones",
                boards.clone(),
                |boards: BoardsCore, before, at_most| async move {
                    boards.forget_tombstones_laid_before(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-board-hearings", context.clock.clone())),
            Arc::new(rebuild_lists),
        ])
}

pub struct BoardFeature;

impl Feature for BoardFeature {
    const NAME: &'static str = "boards";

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
            boards_store::codec(),
            boards_messaging::message_for,
            context,
            snapshots,
        )?;

        let tombstones = InMemoryTombstones::new();
        let catalog = Arc::new(InMemoryBoardCatalog::new(tombstones.clone()));
        let registry = Arc::new(InMemoryRegistry::new());
        let belongings = Arc::new(InMemoryBelongings::new(tombstones.clone()));
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let tombstones = Arc::new(tombstones);
        wiring::snapshots::join(
            snapshots,
            &format!("{}/catalog", Self::NAME),
            catalog.clone(),
        )?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/registry", Self::NAME),
            registry.clone(),
        )?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/belongings", Self::NAME),
            belongings.clone(),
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

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            transactions,
            catalog,
            tombstones,
            registry,
            belongings,
            projects,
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
            boards_store::codec(),
            boards_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(boards_catalog::PostgresBoardCatalog::new(pool.clone())),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            registry: Arc::new(registry::PostgresRegistry::new(pool.clone())),
            belongings: Arc::new(belongings::PostgresBelongings::new(pool.clone())),
            projects: Arc::new(projects_support::PostgresKnownProjects::new(pool.clone())),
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
            boards_catalog::postgres::migrations(),
            tombstones::postgres::migrations(),
            registry::postgres::migrations(),
            belongings::postgres::migrations(),
            projects_support::postgres::migrations(),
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
            boards_store::codec(),
            boards_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(boards_catalog::SqliteBoardCatalog::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            registry: Arc::new(registry::SqliteRegistry::new(pool.clone())),
            belongings: Arc::new(belongings::SqliteBelongings::new(pool.clone())),
            projects: Arc::new(projects_support::SqliteKnownProjects::new(pool.clone())),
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
            boards_catalog::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            registry::sqlite::migrations(),
            belongings::sqlite::migrations(),
            projects_support::sqlite::migrations(),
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use wiring::Messaging;

    use clock::FixedClock;
    use messaging::{InMemoryDeliveries, InProcessDispatcher};
    use time::{Duration, OffsetDateTime};
    use tombstones::TOMBSTONES_KEPT_FOR;

    use wiring::Secrets;

    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    fn a_context() -> Context {
        Context {
            with_accounts: false,
            clock: Arc::new(FixedClock::new(
                NOW + TOMBSTONES_KEPT_FOR + Duration::SECOND,
            )),
            messaging: Messaging::in_process(Arc::new(InProcessDispatcher::queueing_to(Arc::new(
                InMemoryDeliveries::new(),
            )))),
            secrets: Secrets::drawn(),
        }
    }

    #[tokio::test]
    async fn the_feature_forgets_its_old_tombstones_and_hearings_as_chores() {
        // given: the wired feature with a tombstone past keeping and one not
        let context = a_context();
        let ports = BoardFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = BoardFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        for (idea, laid) in [
            ("idea_long_gone", NOW),
            ("idea_just_gone", NOW + Duration::SECOND),
        ] {
            core(&ports, &context)
                .lay_tombstone(None, idea, laid)
                .await
                .expect("laying a tombstone should succeed");
        }

        // when: its chores are taken
        let [ended, chore, hearings, rebuilding] = wired.chores.as_slice() else {
            panic!("the feature hands over four chores");
        };

        // then: one forgets the boards discarded long ago
        assert_eq!(ended.named(), "forget-ended-boards");
        // and: one forgets old hearings
        assert_eq!(hearings.named(), "forget-old-board-hearings");
        // and: one rebuilds its lists
        assert_eq!(rebuilding.named(), "rebuild-board-lists");
        // and: one forgets the tombstones past keeping, its own and those of who may do what
        assert_eq!(chore.named(), "forget-old-board-tombstones");
        assert_eq!(
            chore
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            1,
            "the long gone one's, laid once for the idea and what it belonged to"
        );
    }
}
