use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use accounts_support::InMemoryAccountPeople;
use async_trait::async_trait;
use chores::{Chore, ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, ForgetEndedStreams};
use guests_support::{InMemoryGuestAccess, KnownGuestAccess};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimit, Throttles};
use live::{Broadcaster, Teller};
use outbox::Outbox;
use readings_catalog::{
    InMemoryKnownSceneTexts, InMemoryKnownWorks, InMemoryReadingCopyCatalog,
    InMemoryReadingCopyContents,
};
use readings_core::{
    AccountParts, KnownSceneTexts, KnownWorks, ReadingCopyCatalog, ReadingCopyContents,
    ReadingCopyEvent, ReadingStores, ReadingsCore, Remembered,
};
use readings_messaging::{
    CatalogueReadingCopiesListener, DeleteCopiesOfDeletedProjectListener,
    ForgetMakersOfDeletedAccountsListener, KeepOutlinesListener, KeepSceneTextsListener,
    KeepWorkLanguagesListener, KeepWorkTitlesListener, LetGuestsReadListener,
    ReadingCopyCatalogRebuild, RememberAccountNamesListener, RememberRolesListener,
    RememberStandingListener, SweepCopiesOfDeletedProjectListener,
};
use readings_rest::WorkChanges;
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use wiring::{Context, EventSourced, Feature, Heard, Snapshots, Unprepared, Wired};

/// How many copies due for deletion are deleted together, before the chore asks for more.
const DUE_EACH_BATCH: u64 = 100;

/// Once an hour, deletes the reading copies whose deletion has come, with what they hold.
/// The dates run on while a project lies in the trash, as its readers were told them.
struct DeleteDueCopies {
    readings: ReadingsCore,
}

#[async_trait]
impl Chore for DeleteDueCopies {
    fn named(&self) -> &'static str {
        "delete-due-reading-copies"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    /// Asks again while a whole batch was deleted.
    /// Copies deleted already stay listed until their deletion is heard, so a batch of those ends it rather than asking for them again.
    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let mut deleted = 0;

        loop {
            let batch = self.readings.delete_due_copies(DUE_EACH_BATCH).await?;
            deleted += batch;
            if batch < DUE_EACH_BATCH {
                return Ok(deleted);
            }
        }
    }
}

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub works: Arc<dyn KnownWorks>,
    pub scene_texts: Arc<dyn KnownSceneTexts>,
    pub copies: Arc<dyn ReadingCopyCatalog>,
    pub accounts: AccountParts,
    pub guest_access: Arc<dyn KnownGuestAccess>,
    pub reading_copy_contents: Arc<dyn ReadingCopyContents>,
    pub events: Arc<dyn EventStore<ReadingCopyEvent>>,
    pub tombstones: Arc<dyn Tombstones>,
    pub transactions: Arc<dyn Transactions>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    pub throttles: Arc<dyn Throttles>,
    /// How many reading copies one account may make in each stretch of time.
    pub making_reading_copies: RateLimit,
    /// How many reading copies one project may have.
    pub reading_copies_each_project: usize,
    /// Where the rebuilds of its lists stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
}

/// The core, telling whoever follows a work through the teller.
pub fn core(ports: &Ports, context: &Context, teller: Teller<WorkChanges>) -> ReadingsCore {
    ReadingsCore::new(
        ReadingStores {
            events: ports.events.clone(),
            copies: ports.copies.clone(),
            reading_copy_contents: ports.reading_copy_contents.clone(),
            followers: Arc::new(readings_rest::TellingFollowers::new(
                ports.works.clone(),
                ports.scene_texts.clone(),
                teller,
            )),
            tombstones: ports.tombstones.clone(),
            transactions: ports.transactions.clone(),
            throttles: ports.throttles.clone(),
        },
        Remembered {
            works: ports.works.clone(),
            scene_texts: ports.scene_texts.clone(),
            accounts: ports.accounts.clone(),
            guest_access: ports.guest_access.clone(),
            access: ports.heard.access.clone(),
        },
        ports.heard.authorizer(context),
        context.clock.clone(),
    )
    .limiting_making(ports.making_reading_copies)
    .keeping_reading_copies_each_project(ports.reading_copies_each_project)
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    wire_telling(ports, context, Broadcaster::new()).await
}

/// Wires the feature, telling whoever follows a work through the broadcaster given.
/// A core built with `core` on a teller of the same broadcaster tells the same followers.
pub async fn wire_telling(
    ports: &Ports,
    context: &Context,
    broadcaster: Broadcaster<WorkChanges>,
) -> Result<Wired, Unprepared> {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let readings = core(
        ports,
        context,
        context
            .teller(broadcaster.clone(), messaging::Topic::named("readings"))
            .await?,
    );

    let rebuild_lists = RebuildLists::of(
        "rebuild-reading-lists",
        ReadingsFeature::NAME,
        vec![Arc::new(ReadingCopyCatalogRebuild::new(readings.clone()))],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );
    let start_rebuilds = rebuild_lists.on_request("start-reading-rebuilds");

    let wired = Wired::serving(readings_rest::router(readings.clone()))
        .followed_live(vec![readings_rest::topic(readings.clone(), broadcaster)])
        .listening(vec![
            Arc::new(hearing.inboxed(RememberRolesListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(KeepOutlinesListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(KeepWorkTitlesListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(KeepWorkLanguagesListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(KeepSceneTextsListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(CatalogueReadingCopiesListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(RememberAccountNamesListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(ForgetMakersOfDeletedAccountsListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(LetGuestsReadListener::new(readings.clone()))),
            Arc::new(hearing.inboxed(SweepCopiesOfDeletedProjectListener::new(
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(DeleteCopiesOfDeletedProjectListener::new(readings.clone())),
            Arc::new(start_rebuilds),
        ])
        .doing_chores(vec![
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-reading-copies",
                readings.clone(),
                |readings: ReadingsCore, before, at_most| async move {
                    readings.forget_ended_reading_copies(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(DeleteDueCopies {
                readings: readings.clone(),
            }),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-readings-tombstones",
                readings,
                |readings: ReadingsCore, before, at_most| async move {
                    readings
                        .forget_tombstones_laid_before(before, at_most)
                        .await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-readings-hearings", context.clock.clone())),
            Arc::new(ForgetOldTries::new(
                "forget-old-readings-tries",
                ports.throttles.clone(),
                context.clock.clone(),
            )),
            Arc::new(rebuild_lists),
        ]);

    Ok(wired)
}

pub struct ReadingsFeature;

impl Feature for ReadingsFeature {
    const NAME: &'static str = "readings";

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
            readings_store::codec(),
            readings_messaging::message_for,
            context,
            snapshots,
        )?;

        let tombstones = InMemoryTombstones::new();
        let works = Arc::new(InMemoryKnownWorks::new(tombstones.clone()));
        let scene_texts = Arc::new(InMemoryKnownSceneTexts::new(tombstones.clone()));
        let copies = Arc::new(InMemoryReadingCopyCatalog::new());
        let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
        let guest_access = Arc::new(InMemoryGuestAccess::new(tombstones.clone()));
        let reading_copy_contents = Arc::new(InMemoryReadingCopyContents::new());
        let tombstones = Arc::new(tombstones);
        wiring::snapshots::join(snapshots, &format!("{}/works", Self::NAME), works.clone())?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/scene-texts", Self::NAME),
            scene_texts.clone(),
        )?;
        wiring::snapshots::join(snapshots, &format!("{}/copies", Self::NAME), copies.clone())?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/accounts", Self::NAME),
            accounts.clone(),
        )?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/guest-access", Self::NAME),
            guest_access.clone(),
        )?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/reading-copy-contents", Self::NAME),
            reading_copy_contents.clone(),
        )?;
        wiring::snapshots::join(
            snapshots,
            &format!("{}/tombstones", Self::NAME),
            tombstones.clone(),
        )?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            works,
            scene_texts,
            copies,
            accounts: AccountParts::of(accounts),
            guest_access,
            reading_copy_contents,
            events,
            tombstones,
            transactions,
            heard: Heard::in_memory(Self::NAME, context, snapshots).await?,
            outbox,
            throttles: Arc::new(InMemoryThrottles::default()),
            making_reading_copies: readings_core::MAKING_READING_COPIES_ALLOWED,
            reading_copies_each_project: readings_core::READING_COPIES_PER_PROJECT.most(),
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
            readings_store::codec(),
            readings_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            works: Arc::new(readings_catalog::PostgresKnownWorks::new(pool.clone())),
            scene_texts: Arc::new(readings_catalog::PostgresKnownSceneTexts::new(pool.clone())),
            copies: Arc::new(readings_catalog::PostgresReadingCopyCatalog::new(
                pool.clone(),
            )),
            accounts: AccountParts::of(Arc::new(accounts_support::PostgresAccountPeople::new(
                pool.clone(),
            ))),
            guest_access: Arc::new(guests_support::PostgresGuestAccess::new(pool.clone())),
            reading_copy_contents: Arc::new(readings_catalog::PostgresReadingCopyContents::new(
                pool.clone(),
            )),
            events,
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            transactions,
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
            outbox,
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            throttles: Arc::new(limits::PostgresThrottles::new(pool)),
            making_reading_copies: readings_core::MAKING_READING_COPIES_ALLOWED,
            reading_copies_each_project: readings_core::READING_COPIES_PER_PROJECT.most(),
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            readings_catalog::postgres::migrations(),
            limits::postgres::migrations(),
            accounts_support::postgres::migrations(),
            guests_support::postgres::migrations(),
            tombstones::postgres::migrations(),
            outline_support::postgres::migrations(),
            trash_support::postgres::migrations(),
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
            readings_store::codec(),
            readings_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            works: Arc::new(readings_catalog::SqliteKnownWorks::new(pool.clone())),
            scene_texts: Arc::new(readings_catalog::SqliteKnownSceneTexts::new(pool.clone())),
            copies: Arc::new(readings_catalog::SqliteReadingCopyCatalog::new(
                pool.clone(),
            )),
            accounts: AccountParts::of(Arc::new(accounts_support::SqliteAccountPeople::new(
                pool.clone(),
            ))),
            guest_access: Arc::new(guests_support::SqliteGuestAccess::new(pool.clone())),
            reading_copy_contents: Arc::new(readings_catalog::SqliteReadingCopyContents::new(
                pool.clone(),
            )),
            events,
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            transactions,
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
            outbox,
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            throttles: Arc::new(limits::SqliteThrottles::new(pool)),
            making_reading_copies: readings_core::MAKING_READING_COPIES_ALLOWED,
            reading_copies_each_project: readings_core::READING_COPIES_PER_PROJECT.most(),
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            readings_catalog::sqlite::migrations(),
            limits::sqlite::migrations(),
            accounts_support::sqlite::migrations(),
            guests_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            outline_support::sqlite::migrations(),
            trash_support::sqlite::migrations(),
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
    use eventsourcing::{AccountId, Version};
    use messaging::{InMemoryDeliveries, InProcessDispatcher};
    use readings_core::SceneLink;
    use time::{Duration, OffsetDateTime};
    use tombstones::TOMBSTONES_KEPT_FOR;

    use wiring::Secrets;

    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    #[tokio::test]
    async fn the_feature_deletes_due_copies_and_forgets_its_old_tombstones_hearings_and_tries_as_chores()
     {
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
        let ports = ReadingsFeature::in_memory(&context, None)
            .await
            .expect("the ports should be ready");
        let wired = ReadingsFeature::wire(&ports, &context)
            .await
            .expect("the feature should be wired");
        // and: one scene deleted long ago and one just now
        for (scene, laid) in [
            ("scene_long_gone", NOW),
            ("scene_just_gone", NOW + Duration::SECOND),
        ] {
            let mut transaction = ports
                .transactions
                .begin()
                .await
                .expect("beginning should succeed");
            ports
                .scene_texts
                .forget_scene(&mut transaction, &SceneLink::from(scene), laid)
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

        // when: its chores are looked at
        let [ended, due, tombstones, hearings, tries, rebuilding] = wired.chores.as_slice() else {
            panic!("the feature hands over six chores");
        };

        // then: one forgets the copies deleted long ago
        assert_eq!(ended.named(), "forget-ended-reading-copies");
        // and: one deletes the copies due for deletion, one forgets the old records of who may read, one old hearings and one old tries
        assert_eq!(due.named(), "delete-due-reading-copies");
        assert_eq!(tombstones.named(), "forget-old-readings-tombstones");
        assert_eq!(hearings.named(), "forget-old-readings-hearings");
        assert_eq!(tries.named(), "forget-old-readings-tries");
        // and: one rebuilds its lists
        assert_eq!(rebuilding.named(), "rebuild-reading-lists");
        // and: the tombstones chore forgets only the long gone scene and the long gone account
        assert_eq!(
            tombstones
                .carry_out()
                .await
                .expect("the chore should be carried out"),
            2
        );
    }
}
