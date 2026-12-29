use std::sync::Arc;

use chores::{ChoreLeases, InMemoryChoreLeases};
use outbox::Outbox;
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use trash_catalog::InMemoryTrashList;
use trash_core::{TrashCore, TrashList, TrashStores};
use trash_messaging::{ListTheTrashListener, RememberRolesListener, RememberStandingListener};
use wiring::{Context, Feature, Heard, Snapshots, Unprepared, Wired};

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub transactions: Arc<dyn Transactions>,
    pub list: Arc<dyn TrashList>,
    pub tombstones: Arc<dyn Tombstones>,
    pub heard: Heard,
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let trash = TrashCore::new(
        TrashStores {
            transactions: ports.transactions.clone(),
            list: ports.list.clone(),
            tombstones: ports.tombstones.clone(),
        },
        ports.heard.access.clone(),
        ports.heard.authorizer(context),
        context.clock.clone(),
    );

    let wired = Wired::serving(trash_rest::router(trash.clone()))
        .listening(vec![
            Arc::new(hearing.inboxed(ListTheTrashListener::new(trash.clone()))),
            Arc::new(hearing.inboxed(RememberRolesListener::new(trash.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(trash.clone()))),
        ])
        .doing_chores(vec![
            Arc::new(ForgetOldTombstones::of(
                "forget-old-trash-tombstones",
                trash,
                |trash: TrashCore, before, at_most| async move {
                    trash.forget_tombstones_laid_before(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-trash-hearings", context.clock.clone())),
        ]);

    Ok(wired)
}

pub struct TrashFeature;

impl Feature for TrashFeature {
    const NAME: &'static str = "trash";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        let tombstones = InMemoryTombstones::new();
        let list = Arc::new(InMemoryTrashList::new(tombstones.clone()));
        let tombstones = Arc::new(tombstones);
        wiring::snapshots::join(snapshots, &format!("{}/list", Self::NAME), list.clone())?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/tombstones", Self::NAME),
            tombstones.clone(),
        )?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            transactions: Arc::new(wiring::snapshots::transactions(snapshots)),
            list,
            tombstones,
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
            list: Arc::new(trash_catalog::PostgresTrashList::new(pool.clone())),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            trash_catalog::postgres::migrations(),
            tombstones::postgres::migrations(),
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
            list: Arc::new(trash_catalog::SqliteTrashList::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            trash_catalog::sqlite::migrations(),
            tombstones::sqlite::migrations(),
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

    use clock::FixedClock;
    use messaging::{InMemoryDeliveries, InProcessDispatcher};
    use time::{Duration, OffsetDateTime};
    use tombstones::TOMBSTONES_KEPT_FOR;
    use trash_core::Kind;
    use wiring::{Messaging, Secrets};

    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    #[tokio::test]
    async fn the_feature_lists_the_trash_and_forgets_its_old_tombstones_and_hearings_as_chores() {
        // given: the feature wired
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
        let ports = TrashFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = TrashFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        // and: one thing deleted for good long ago and one just now
        for (id, laid) in [
            ("idea_long_gone", NOW),
            ("idea_just_gone", NOW + Duration::SECOND),
        ] {
            let mut transaction = ports
                .transactions
                .begin()
                .await
                .expect("beginning should succeed");
            ports
                .list
                .forget(&mut transaction, Kind::Idea, id, laid)
                .await
                .expect("forgetting should succeed");
            transaction
                .finish()
                .await
                .expect("finishing should succeed");
        }

        // when: its chores are looked at
        let [tombstones, hearings] = wired.chores.as_slice() else {
            panic!("the feature hands over two chores");
        };

        // then: one forgets old tombstones and one old hearings
        assert_eq!(tombstones.named(), "forget-old-trash-tombstones");
        assert_eq!(hearings.named(), "forget-old-trash-hearings");
        // and: it lists the trash and hears who may read it
        for listening in [
            "list-the-trash",
            "trash-remember-roles",
            "trash-remember-standing",
        ] {
            assert!(
                wired
                    .listeners
                    .iter()
                    .any(|listener| listener.named().as_str() == listening),
                "{listening}"
            );
        }
        // and: the tombstones chore forgets only the long gone thing
        assert_eq!(
            tombstones
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            1
        );
    }
}
