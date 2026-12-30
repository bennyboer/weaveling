mod telling;

use std::sync::Arc;

use async_trait::async_trait;
use belongings::{Belongings, InMemoryBelongings};
use chores::{ChoreLeases, InMemoryChoreLeases};
use live::Broadcaster;
use outbox::{InMemoryOutbox, Outbox};
use projects_support::{InMemoryKnownProjects, KnownProjects};
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores};
use scenes_catalog::{InMemoryQuotationRestylingTasks, InMemorySceneCatalog};
use scenes_core::{
    QuotationRestylingTasks, Remembered, SceneCatalog, SceneStore, SceneStores, ScenesCore,
};
use scenes_messaging::{
    CatalogueScenesListener, DeleteOnProjectDeletedListener, RememberProjectsOfIdeasListener,
    RememberRolesListener, RememberStandingListener, RestyleOnQuotationChangedListener,
    SceneCatalogRebuild, UnlinkOnDeleteListener,
};
use scenes_store::InMemorySceneStore;
use scenes_sync::LiveScenes;
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use trash_keeping::{InMemoryTrash, PurgeTheTrash, Trash};
use wiring::{Context, Feature, Heard, Settling, Snapshots, Unprepared, Wired};

use crate::telling::TellTheUntold;

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub store: Arc<dyn SceneStore>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn SceneCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub trash: Arc<dyn Trash>,
    pub quotation_restyling_tasks: Arc<dyn QuotationRestylingTasks>,
    pub belongings: Arc<dyn Belongings>,
    pub projects: Arc<dyn KnownProjects>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its lists stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
    /// How many scenes one project may hold.
    pub scenes_each_project: usize,
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let scenes_told = Broadcaster::new();
    let catalog: Arc<dyn SceneCatalog> = Arc::new(scenes_rest::TellingScenes::around(
        ports.catalog.clone(),
        context
            .teller(scenes_told.clone(), messaging::Topic::named("scenes"))
            .await?,
    ));
    let restylings = Broadcaster::new();
    let tasks: Arc<dyn QuotationRestylingTasks> =
        Arc::new(scenes_rest::TellingRestylingTasks::around(
            ports.quotation_restyling_tasks.clone(),
            context
                .teller(
                    restylings.clone(),
                    messaging::Topic::named("quotation-restylings"),
                )
                .await?,
        ));
    let core = ScenesCore::new(
        SceneStores {
            store: ports.store.clone(),
            transactions: ports.transactions.clone(),
            catalog,
            tombstones: ports.tombstones.clone(),
            tasks,
            trash: ports.trash.clone(),
        },
        Remembered {
            belongings: ports.belongings.clone(),
            projects: ports.projects.clone(),
            access: ports.heard.access.clone(),
        },
        ports.heard.authorizer(context),
        context.clock.clone(),
    )
    .keeping_scenes_each_project(ports.scenes_each_project);

    let unlink = hearing.inboxed(UnlinkOnDeleteListener::new(core.clone()));
    let remember_projects_of_ideas =
        hearing.inboxed(RememberProjectsOfIdeasListener::new(core.clone()));
    let sweep = DeleteOnProjectDeletedListener::new(
        core.clone(),
        context.messaging.publisher.clone(),
        context.clock.clone(),
    );
    let catalogue = hearing.inboxed(CatalogueScenesListener::new(core.clone()));
    let remember_roles = hearing.inboxed(RememberRolesListener::new(core.clone()));
    let remember_standing = hearing.inboxed(RememberStandingListener::new(core.clone()));
    let live =
        LiveScenes::relaying_over(core.clone(), context.messaging.broadcasting.clone()).await?;
    let restyle = RestyleOnQuotationChangedListener::new(
        core.clone(),
        Arc::new(live.clone()),
        context.messaging.publisher.clone(),
        context.clock.clone(),
    );

    let rebuild_lists = RebuildLists::of(
        "rebuild-scene-lists",
        SceneFeature::NAME,
        vec![Arc::new(SceneCatalogRebuild::new(core.clone()))],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );
    let start_rebuilds = rebuild_lists.on_request("start-scene-rebuilds");

    let routes =
        scenes_rest::router(core.clone()).merge(scenes_rest::quotation_restylings(core.clone()));
    let routes = routes.merge(scenes_sync::router(live.clone()));
    let wired = Wired::serving(routes)
        .followed_live(vec![
            scenes_rest::scenes_topic(core.clone(), scenes_told),
            scenes_rest::restylings_topic(core.clone(), restylings),
        ])
        .listening(vec![
            Arc::new(sweep),
            Arc::new(unlink),
            Arc::new(remember_projects_of_ideas),
            Arc::new(catalogue),
            Arc::new(restyle),
            Arc::new(remember_roles),
            Arc::new(remember_standing),
            Arc::new(start_rebuilds),
        ])
        .settling_before_stopping(vec![Arc::new(SettlingLiveScenes(live.clone()))])
        .doing_chores(vec![
            Arc::new(PurgeTheTrash::new(
                "purge-the-scenes-trash",
                ports.trash.clone(),
                Arc::new(core.clone()),
                context.clock.clone(),
            )),
            Arc::new(TellTheUntold::of(live)),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-scene-tombstones",
                core.clone(),
                |core: ScenesCore, before, at_most| async move {
                    core.forget_tombstones_laid_before(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-scene-hearings", context.clock.clone())),
            Arc::new(rebuild_lists),
        ]);

    Ok(wired)
}

struct SettlingLiveScenes(LiveScenes);

#[async_trait]
impl Settling for SettlingLiveScenes {
    async fn settle(&self) {
        self.0.settle().await;
    }
}

pub struct SceneFeature;

impl Feature for SceneFeature {
    const NAME: &'static str = "scenes";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        let tombstones = InMemoryTombstones::new();
        let outbox = Arc::new(InMemoryOutbox::new(
            context.messaging.publisher.clone(),
            context.clock.clone(),
        ));
        let store = Arc::new(InMemorySceneStore::new().enqueuing_to(
            outbox.clone(),
            context.clock.clone(),
            scenes_messaging::message_for,
        ));
        let catalog = Arc::new(InMemorySceneCatalog::new(tombstones.clone()));
        let quotation_restyling_tasks = Arc::new(InMemoryQuotationRestylingTasks::new());
        let belongings = Arc::new(InMemoryBelongings::new(tombstones.clone()));
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let tombstones = Arc::new(tombstones);
        let trash = Arc::new(InMemoryTrash::new());
        wiring::snapshots::join(snapshots, &format!("{}/outbox", Self::NAME), outbox.clone())?;
        wiring::snapshots::join(snapshots, &format!("{}/store", Self::NAME), store.clone())?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/catalog", Self::NAME),
            catalog.clone(),
        )?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/tombstones", Self::NAME),
            tombstones.clone(),
        )?;
        wiring::snapshots::join(snapshots, &format!("{}/trash", Self::NAME), trash.clone())?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/quotation-restyling-tasks", Self::NAME),
            quotation_restyling_tasks.clone(),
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

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            transactions: Arc::new(wiring::snapshots::transactions(snapshots)),
            store,
            catalog,
            tombstones,
            trash,
            quotation_restyling_tasks,
            belongings,
            projects,
            heard: Heard::in_memory(Self::NAME, context, snapshots).await?,
            outbox,
            rebuilds: Arc::new(InMemoryRebuildRuns::new()),
            scenes_each_project: scenes_core::SCENES_PER_PROJECT.most(),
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
            store: Arc::new(
                scenes_store::PostgresSceneStore::new(pool.clone())
                    .enqueuing(context.clock.clone(), scenes_messaging::message_for),
            ),
            catalog: Arc::new(scenes_catalog::PostgresSceneCatalog::new(pool.clone())),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            trash: Arc::new(trash_keeping::PostgresTrash::new(pool.clone())),
            quotation_restyling_tasks: Arc::new(
                scenes_catalog::PostgresQuotationRestylingTasks::new(pool.clone()),
            ),
            belongings: Arc::new(belongings::PostgresBelongings::new(pool.clone())),
            projects: Arc::new(projects_support::PostgresKnownProjects::new(pool.clone())),
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            outbox: Arc::new(outbox::PostgresOutbox::new(
                pool,
                context.messaging.publisher.clone(),
                context.clock.clone(),
            )),
            scenes_each_project: scenes_core::SCENES_PER_PROJECT.most(),
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            outbox::postgres::migrations(),
            scenes_store::postgres::migrations(),
            scenes_catalog::postgres::migrations(),
            tombstones::postgres::migrations(),
            trash_keeping::postgres::migrations(),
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
        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            transactions: Arc::new(transactions::SqliteTransactions::new(pool.clone())),
            store: Arc::new(
                scenes_store::SqliteSceneStore::new(pool.clone())
                    .enqueuing(context.clock.clone(), scenes_messaging::message_for),
            ),
            catalog: Arc::new(scenes_catalog::SqliteSceneCatalog::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            trash: Arc::new(trash_keeping::SqliteTrash::new(pool.clone())),
            quotation_restyling_tasks: Arc::new(
                scenes_catalog::SqliteQuotationRestylingTasks::new(pool.clone()),
            ),
            belongings: Arc::new(belongings::SqliteBelongings::new(pool.clone())),
            projects: Arc::new(projects_support::SqliteKnownProjects::new(pool.clone())),
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            outbox: Arc::new(outbox::SqliteOutbox::new(
                pool,
                context.messaging.publisher.clone(),
                context.clock.clone(),
            )),
            scenes_each_project: scenes_core::SCENES_PER_PROJECT.most(),
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            outbox::sqlite::migrations(),
            scenes_store::sqlite::migrations(),
            scenes_catalog::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            trash_keeping::sqlite::migrations(),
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
        wire(ports, context).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use wiring::Messaging;

    use clock::FixedClock;
    use messaging::{InMemoryDeliveries, InProcessDispatcher};
    use scenes_core::{KIND, ProjectLink, SceneId};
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
    async fn the_feature_purges_its_trash_tells_what_is_left_untold_forgets_old_tombstones_and_hearings_and_rebuilds_its_lists_as_chores()
     {
        // given: a wired feature
        let context = a_context();
        let ports = SceneFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = SceneFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        // and: one tombstone old enough to forget and one not
        for (made, laid) in [(1, NOW), (2, NOW + Duration::SECOND)] {
            let mut transaction = ports
                .transactions
                .begin()
                .await
                .expect("beginning should succeed");
            ports
                .catalog
                .forget(
                    &mut transaction,
                    SceneId::generate(NOW + Duration::seconds(made)),
                    &ProjectLink::from("project_1"),
                    laid,
                )
                .await
                .expect("forgetting should succeed");
            transaction
                .finish()
                .await
                .expect("finishing should succeed");
        }

        // when: its chores are taken
        let [purging, telling, tombstones, hearings, rebuilding] = wired.chores.as_slice() else {
            panic!("the feature hands over five chores");
        };

        // then: they purge the trash, count, forget tombstones, their own and those of who may do what, forget hearings and rebuild the lists
        assert_eq!(purging.named(), "purge-the-scenes-trash");
        assert_eq!(telling.named(), "tell-scenes-left-untold");
        assert_eq!(tombstones.named(), "forget-old-scene-tombstones");
        assert_eq!(hearings.named(), "forget-old-scene-hearings");
        assert_eq!(rebuilding.named(), "rebuild-scene-lists");
        // and: who may do what is heard from the members and the projects, and rebuilds from the operators
        for listening in [
            "scenes-remember-roles",
            "scenes-remember-standing",
            "start-scene-rebuilds",
        ] {
            assert!(
                wired
                    .listeners
                    .iter()
                    .any(|listener| listener.named().as_str() == listening),
                "{listening}"
            );
        }
        // and: forgetting tombstones forgets only the old one, no membership having ended
        assert_eq!(
            tombstones
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            1
        );
    }

    #[tokio::test]
    async fn the_purging_chore_takes_a_scene_out_of_the_trash_once_its_time_is_over() {
        // given: a wired feature
        let context = a_context();
        let ports = SceneFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = SceneFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        // and: a scene in its trash whose time is over, already gone with its project
        let scene = SceneId::generate(NOW).to_string();
        let mut transaction = ports
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        ports
            .trash
            .put_into(&mut transaction, KIND, &scene, NOW)
            .await
            .expect("putting into the trash should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        // when: the purging chore is carried out
        let purging = wired
            .chores
            .iter()
            .find(|chore| chore.named() == "purge-the-scenes-trash")
            .expect("the feature purges its trash");
        let purged = purging
            .carry_out()
            .await
            .expect("the chore should be carried out");

        // then: the scene is purged and the trash is empty
        assert_eq!(purged, 1);
        assert_eq!(
            ports
                .trash
                .due(context.clock.now(), 10)
                .await
                .expect("asking the trash should succeed"),
            []
        );
    }
}
