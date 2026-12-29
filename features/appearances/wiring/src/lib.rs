use std::sync::Arc;

use appearances_catalog::InMemoryAppearanceCatalog;
use appearances_core::{AppearanceCatalog, AppearanceStores, AppearancesCore, Remembered};
use appearances_messaging::{
    AssetAppearancesListener, ForgetDeletedProjectListener, ForgetDiscardedIdeaListener,
    ProjectOutlineAppearancesListener, ProjectSceneAppearancesListener,
    RememberIdeaProjectListener, RememberRolesListener, RememberStandingListener,
};
use chores::{ChoreLeases, InMemoryChoreLeases};
use live::Broadcaster;
use outbox::Outbox;
use projects_support::{InMemoryKnownProjects, KnownProjects};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use wiring::{Context, Feature, Heard, Snapshots, Unprepared, Wired};

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn AppearanceCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub projects: Arc<dyn KnownProjects>,
    pub heard: Heard,
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let broadcaster = Broadcaster::new();
    let telling: Arc<dyn AppearanceCatalog> =
        Arc::new(appearances_rest::TellingAppearances::around(
            ports.catalog.clone(),
            context
                .teller(broadcaster.clone(), messaging::Topic::named("appearances"))
                .await?,
        ));

    let appearances = AppearancesCore::new(
        AppearanceStores {
            transactions: ports.transactions.clone(),
            catalog: telling,
            tombstones: ports.tombstones.clone(),
        },
        Remembered {
            projects: ports.projects.clone(),
            access: ports.heard.access.clone(),
        },
        ports.heard.authorizer(context),
        context.clock.clone(),
    );

    let wired = Wired::serving(appearances_rest::router(appearances.clone()))
        .followed_live(vec![Arc::new(appearances_rest::AppearancesTopic::new(
            appearances.clone(),
            broadcaster,
        ))])
        .listening(vec![
            Arc::new(hearing.inboxed(ProjectOutlineAppearancesListener::new(appearances.clone()))),
            Arc::new(hearing.inboxed(ProjectSceneAppearancesListener::new(appearances.clone()))),
            Arc::new(hearing.inboxed(ForgetDiscardedIdeaListener::new(appearances.clone()))),
            Arc::new(hearing.inboxed(RememberIdeaProjectListener::new(appearances.clone()))),
            Arc::new(hearing.inboxed(ForgetDeletedProjectListener::new(appearances.clone()))),
            Arc::new(hearing.inboxed(AssetAppearancesListener::new(appearances.clone()))),
            Arc::new(hearing.inboxed(RememberRolesListener::new(appearances.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(appearances.clone()))),
        ])
        .doing_chores(vec![
            Arc::new(ForgetOldTombstones::of(
                "forget-old-appearance-tombstones",
                appearances,
                |appearances: AppearancesCore, before, at_most| async move {
                    appearances
                        .forget_tombstones_laid_before(before, at_most)
                        .await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-appearance-hearings", context.clock.clone())),
        ]);

    Ok(wired)
}

pub struct AppearanceFeature;

impl Feature for AppearanceFeature {
    const NAME: &'static str = "appearances";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        let tombstones = InMemoryTombstones::new();
        let catalog = Arc::new(InMemoryAppearanceCatalog::new(tombstones.clone()));
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let tombstones = Arc::new(tombstones);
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
        wiring::snapshots::join(
            snapshots,
            &format!("{}/projects", Self::NAME),
            projects.clone(),
        )?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            transactions: Arc::new(wiring::snapshots::transactions(snapshots)),
            catalog,
            tombstones,
            projects,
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
            catalog: Arc::new(appearances_catalog::PostgresAppearanceCatalog::new(
                pool.clone(),
            )),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            projects: Arc::new(projects_support::PostgresKnownProjects::new(pool.clone())),
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            appearances_catalog::postgres::migrations(),
            tombstones::postgres::migrations(),
            trash_support::postgres::migrations(),
            projects_support::postgres::migrations(),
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
            catalog: Arc::new(appearances_catalog::SqliteAppearanceCatalog::new(
                pool.clone(),
            )),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            projects: Arc::new(projects_support::SqliteKnownProjects::new(pool.clone())),
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            appearances_catalog::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            trash_support::sqlite::migrations(),
            projects_support::sqlite::migrations(),
        ]
        .into_iter()
        .chain(Heard::sqlite_migrations())
        .collect()
    }

    fn chore_leases(ports: &Ports) -> Arc<dyn ChoreLeases> {
        ports.chore_leases.clone()
    }

    fn outbox(_ports: &Ports) -> Option<Arc<dyn Outbox>> {
        None
    }

    async fn wire(ports: &Ports, context: &Context) -> Result<Wired, wiring::Unprepared> {
        wire(ports, context).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use wiring::Messaging;

    use appearances_core::{IdeaLink, Subject};

    use clock::FixedClock;
    use eventsourcing::{AccountId, Version};
    use messaging::{InMemoryDeliveries, InProcessDispatcher};
    use time::{Duration, OffsetDateTime};
    use tombstones::TOMBSTONES_KEPT_FOR;

    use wiring::Secrets;

    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    #[tokio::test]
    async fn the_feature_forgets_its_old_tombstones_and_hearings_as_chores() {
        // given: a feature whose clock is past how long tombstones are kept
        let context = Context {
            with_accounts: false,
            clock: Arc::new(FixedClock::new(
                NOW + TOMBSTONES_KEPT_FOR + Duration::SECOND,
            )),
            messaging: Messaging::in_process(Arc::new(InProcessDispatcher::queueing_to(Arc::new(
                InMemoryDeliveries::new(),
            )))),
            secrets: Secrets::drawn(),
        };
        let ports = AppearanceFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = AppearanceFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        // and: one subject forgotten long ago and one just now
        for (idea, laid) in [
            ("idea_long_gone", NOW),
            ("idea_just_gone", NOW + Duration::SECOND),
        ] {
            let mut transaction = ports
                .transactions
                .begin()
                .await
                .expect("beginning should succeed");
            ports
                .catalog
                .forget_subject(&mut transaction, &Subject::Idea(IdeaLink::from(idea)), laid)
                .await
                .expect("forgetting should succeed");
            transaction
                .finish()
                .await
                .expect("finishing should succeed");
        }
        // and: one account that left long ago and one just now
        for (account, laid) in [
            ("account_long_gone", NOW),
            ("account_just_gone", NOW + Duration::SECOND),
        ] {
            let mut transaction = ports
                .transactions
                .begin()
                .await
                .expect("beginning should succeed");
            ports
                .heard
                .access
                .remember_role(
                    &mut transaction,
                    "project_loom",
                    &AccountId::from(account),
                    Version::of(2),
                    None,
                    laid,
                )
                .await
                .expect("remembering should succeed");
            transaction
                .finish()
                .await
                .expect("finishing should succeed");
        }

        // when: its chores are handed over
        let [tombstones, hearings] = wired.chores.as_slice() else {
            panic!("the feature hands over two chores");
        };

        // then: one forgets old tombstones, its own and those of who may read, and one old hearings
        assert_eq!(tombstones.named(), "forget-old-appearance-tombstones");
        assert_eq!(hearings.named(), "forget-old-appearance-hearings");
        // and: the tombstones chore forgets only the long gone subject and the long gone account
        assert_eq!(
            tombstones
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            2
        );
    }
}
