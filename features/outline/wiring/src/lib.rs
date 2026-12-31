use std::sync::Arc;

use belongings::{Belongings, InMemoryBelongings};
use chores::{ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, ForgetEndedStreams};
use live::{BroadcastChangesListener, Broadcaster};
use outbox::Outbox;
use outline_catalog::InMemoryOutlineCatalog;
use outline_contract::EVERY_OUTLINE;
use outline_core::{OutlineCatalog, OutlineEvent, OutlineStores, OutlinesCore, Remembered};
use outline_messaging::{
    CatalogueOutlinesListener, DetachEverywhereListener, DetachGoneAttachmentsListener,
    DetachOnDeleteListener, DetachOnSceneDeletedListener, DiscardOutlinesOnProjectDeletedListener,
    IndexAttachmentsListener, OutlineCatalogRebuild, RememberDeletedProjectsListener,
    RememberProjectsOfIdeasListener, RememberProjectsOfScenesListener, RememberRolesListener,
    RememberStandingListener, TellStateListener,
};
use projects_support::{InMemoryKnownProjects, KnownProjects};
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores};
use registry::{InMemoryRegistry, Registry};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use wiring::{Context, EventSourced, Feature, Heard, Snapshots, Wired};

use crate::forgetting::ForgetRemovedSections;

mod forgetting;

pub const LIVE: &str = "broadcast-outline-changes";

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub events: Arc<dyn EventStore<OutlineEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn OutlineCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub registry: Arc<dyn Registry>,
    pub belongings: Arc<dyn Belongings>,
    pub projects: Arc<dyn KnownProjects>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its lists stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
}

pub fn core(ports: &Ports, context: &Context) -> OutlinesCore {
    OutlinesCore::new(
        OutlineStores {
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
    let outlines = core(ports, context);
    let catalogue = hearing.inboxed(CatalogueOutlinesListener::new(outlines.clone()));
    let index = hearing.inboxed(IndexAttachmentsListener::new(
        outlines.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let detach_deleted_ideas = hearing.inboxed(DetachOnDeleteListener::new(
        outlines.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let detach_deleted_scenes = hearing.inboxed(DetachOnSceneDeletedListener::new(
        outlines.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let detach_everywhere = hearing.inboxed(DetachEverywhereListener::new(outlines.clone()));
    let detach_gone = hearing.inboxed(DetachGoneAttachmentsListener::new(outlines.clone()));
    let remember_deleted_projects = hearing.inboxed(RememberDeletedProjectsListener::new(
        outlines.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let remember_projects_of_ideas =
        hearing.inboxed(RememberProjectsOfIdeasListener::new(outlines.clone()));
    let remember_projects_of_scenes =
        hearing.inboxed(RememberProjectsOfScenesListener::new(outlines.clone()));
    let sweep = DiscardOutlinesOnProjectDeletedListener::new(outlines.clone());
    let remember_roles = hearing.inboxed(RememberRolesListener::new(outlines.clone()));
    let remember_standing = hearing.inboxed(RememberStandingListener::new(outlines.clone()));
    let tell_state = hearing.inboxed(TellStateListener::new(
        outlines.clone(),
        ports.outbox.clone(),
        context.clock.clone(),
    ));
    let rebuild_lists = RebuildLists::of(
        "rebuild-outline-lists",
        OutlineFeature::NAME,
        vec![Arc::new(OutlineCatalogRebuild::new(outlines.clone()))],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );
    let start_rebuilds = rebuild_lists.on_request("start-outline-rebuilds");
    let broadcaster = Broadcaster::new();
    let broadcast =
        BroadcastChangesListener::new(LIVE, EVERY_OUTLINE, broadcaster.clone(), |published| {
            vec![outline_rest::OutlineChanges(published.aggregate.id.clone())]
        });

    Wired::serving(outline_rest::router(outlines.clone()))
        .followed_live(vec![Arc::new(outline_rest::OutlinesTopic::new(
            outlines.clone(),
            broadcaster,
        ))])
        .listening(vec![
            Arc::new(broadcast),
            Arc::new(catalogue),
            Arc::new(index),
            Arc::new(detach_deleted_ideas),
            Arc::new(detach_deleted_scenes),
            Arc::new(detach_everywhere),
            Arc::new(detach_gone),
            Arc::new(remember_deleted_projects),
            Arc::new(remember_projects_of_ideas),
            Arc::new(remember_projects_of_scenes),
            Arc::new(sweep),
            Arc::new(remember_roles),
            Arc::new(remember_standing),
            Arc::new(tell_state),
            Arc::new(start_rebuilds),
        ])
        .doing_chores(vec![
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-outlines",
                outlines.clone(),
                |outlines: OutlinesCore, before, at_most| async move {
                    outlines.forget_ended_outlines(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-outline-tombstones",
                outlines.clone(),
                |outlines: OutlinesCore, before, at_most| async move {
                    outlines
                        .forget_tombstones_laid_before(before, at_most)
                        .await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-outline-hearings", context.clock.clone())),
            Arc::new(rebuild_lists),
            Arc::new(ForgetRemovedSections::new(outlines.clone())),
        ])
}

pub struct OutlineFeature;

impl Feature for OutlineFeature {
    const NAME: &'static str = "outline";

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
            outline_store::codec(),
            outline_messaging::message_for,
            context,
            snapshots,
        )?;

        let tombstones = InMemoryTombstones::new();
        let catalog = Arc::new(InMemoryOutlineCatalog::new(tombstones.clone()));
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
            outline_store::codec(),
            outline_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(outline_catalog::PostgresOutlineCatalog::new(pool.clone())),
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
            outline_catalog::postgres::migrations(),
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
            outline_store::codec(),
            outline_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(outline_catalog::SqliteOutlineCatalog::new(pool.clone())),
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
            outline_catalog::sqlite::migrations(),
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
    use outline_core::Attachment;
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
        // given: a feature whose clock is past how long tombstones are kept
        let context = a_context();
        let ports = OutlineFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = OutlineFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        // and: one tombstone laid long ago and one just now
        for (gone, laid) in [
            (Attachment::scene("scene_long_gone"), NOW),
            (Attachment::idea("idea_just_gone"), NOW + Duration::SECOND),
        ] {
            core(&ports, &context)
                .lay_tombstone(None, &gone, laid)
                .await
                .expect("laying a tombstone should succeed");
        }

        // when: its chores are handed over
        let [ended, chore, hearings, rebuilding, removed] = wired.chores.as_slice() else {
            panic!("the feature hands over five chores");
        };

        // then: one forgets the outlines discarded long ago
        assert_eq!(ended.named(), "forget-ended-outlines");
        // and: one forgets old hearings
        assert_eq!(hearings.named(), "forget-old-outline-hearings");
        // and: one rebuilds its lists
        assert_eq!(rebuilding.named(), "rebuild-outline-lists");
        // and: one forgets the sections removed long ago
        assert_eq!(removed.named(), "forget-removed-sections");
        // and: the other forgets only the long gone tombstone, no membership having ended
        assert_eq!(chore.named(), "forget-old-outline-tombstones");
        assert_eq!(
            chore
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            1,
            "the long gone one's, laid once for the outline and what it belonged to"
        );
    }
}
