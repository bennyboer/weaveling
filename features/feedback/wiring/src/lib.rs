use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use accounts_support::InMemoryAccountPeople;
use async_trait::async_trait;
use chores::{Chore, ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, ForgetEndedStreams, InMemoryEventStore};
use feedback_catalog::{
    InMemoryDraftsDropped, InMemoryFeedbackCatalog, InMemoryKnownGuests,
    InMemoryKnownProjectGuests, InMemoryPendingDraftCatalog, InMemoryWatchCatalog,
};
use feedback_core::{
    AccountParts, DraftsDropped, FeedbackCatalog, FeedbackCore, FeedbackEvent, FeedbackStores,
    KnownGuests, KnownProjectGuests, PendingDraftCatalog, ReadingCopyParts, Remembered,
    WatchCatalog, WatchesEvent,
};
use feedback_messaging::{
    CatalogueFeedbackListener, CatalogueWatchesListener, DropDraftsOfDeletedAccountListener,
    DropDraftsOfGuestsGoneListener, EraseCommentsOfDeletedAccountListener,
    EraseCommentsOfGuestsForgottenListener, EraseOrphanedFeedbackListener, FeedbackCatalogRebuild,
    LetGuestsGiveFeedbackListener, RememberAccountNamesListener, RememberGuestNamesListener,
    RememberKnownProjectGuestsListener, RememberReadingCopiesListener, RememberRolesListener,
    RememberStandingListener, SettleLeftByWriterGoneListener, StopWatchingDeletedThreadsListener,
    SweepFeedbackOfDeletedReadingCopyListener, WatchCatalogRebuild, WatchReadingCopiesMadeListener,
    WatchThreadsWrittenInListener,
};
use feedback_rest::{GivenFeedbackChanges, TellingFollowers};
use guests_support::{InMemoryGuestAccess, KnownGuestAccess};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimit, Throttles};
use live::{Broadcaster, Teller};
use outbox::{InMemoryOutbox, Outbox};
use readings_support::InMemoryKnownReadingCopies;
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
use wiring::EventSourced;
use wiring::snapshots::Snapshotted;
use wiring::{Context, Feature, Heard, Snapshots, Unprepared, Wired};

/// How many closed reading copies have their drafts dropped together, before the chore asks for more.
const CLOSED_EACH_BATCH: usize = 100;

/// Once an hour, drops the drafts left unsubmitted in the reading copies that closed, as nobody may submit them any more.
struct DropDraftsOfClosedCopies {
    feedback: FeedbackCore,
}

#[async_trait]
impl Chore for DropDraftsOfClosedCopies {
    fn named(&self) -> &'static str {
        "drop-drafts-of-closed-reading-copies"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    /// Asks again while a whole batch of copies was done.
    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let mut done = 0;
        loop {
            let batch = self
                .feedback
                .drop_drafts_of_closed_copies(CLOSED_EACH_BATCH)
                .await?;
            done += batch;
            if batch < CLOSED_EACH_BATCH as u64 {
                return Ok(done);
            }
        }
    }
}

/// How many drafts that waited too long on their copy are settled together, before the chore asks for more.
const PENDING_EACH_BATCH: usize = 100;

/// Every ten minutes, settles the drafts that waited on their reading copy for more than an hour:
/// one whose copy was heard of meanwhile becomes an ordinary draft where it fits, any other is dropped.
struct SettlePendingDrafts {
    feedback: FeedbackCore,
}

#[async_trait]
impl Chore for SettlePendingDrafts {
    fn named(&self) -> &'static str {
        "settle-pending-drafts"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(10 * 60)
    }

    /// Asks again while a whole batch of drafts was settled.
    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let mut done = 0;
        loop {
            let batch = self
                .feedback
                .settle_drafts_pending_too_long(PENDING_EACH_BATCH)
                .await?;
            done += batch;
            if batch < PENDING_EACH_BATCH as u64 {
                return Ok(done);
            }
        }
    }
}

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub feedback: Arc<dyn FeedbackCatalog>,
    pub reading_copies: ReadingCopyParts,
    pub pending_drafts: Arc<dyn PendingDraftCatalog>,
    pub drafts_dropped: Arc<dyn DraftsDropped>,
    pub accounts: AccountParts,
    pub guests: Arc<dyn KnownGuests>,
    pub project_guests: Arc<dyn KnownProjectGuests>,
    pub guest_access: Arc<dyn KnownGuestAccess>,
    pub events: Arc<dyn EventStore<FeedbackEvent>>,
    pub watches: Arc<dyn EventStore<WatchesEvent>>,
    pub watchers: Arc<dyn WatchCatalog>,
    /// The tombstones the feature lays, its own and those of what it remembers of other features.
    pub tombstones: Arc<dyn Tombstones>,
    pub transactions: Arc<dyn Transactions>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its lists stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
    pub throttles: Arc<dyn Throttles>,
    /// How many pieces of feedback one account or guest may give in each stretch of time.
    pub giving_feedback: RateLimit,
}

/// The feedback core over its ports, telling whoever follows its projects live through the teller.
pub fn core(
    ports: &Ports,
    context: &Context,
    teller: Teller<GivenFeedbackChanges>,
) -> FeedbackCore {
    FeedbackCore::new(
        FeedbackStores {
            events: ports.events.clone(),
            feedback: ports.feedback.clone(),
            pending_drafts: ports.pending_drafts.clone(),
            drafts_dropped: ports.drafts_dropped.clone(),
            watches: ports.watches.clone(),
            watchers: ports.watchers.clone(),
            followers: Arc::new(TellingFollowers::new(teller)),
            tombstones: ports.tombstones.clone(),
            transactions: ports.transactions.clone(),
            throttles: ports.throttles.clone(),
        },
        Remembered {
            reading_copies: ports.reading_copies.clone(),
            accounts: ports.accounts.clone(),
            guests: ports.guests.clone(),
            project_guests: ports.project_guests.clone(),
            guest_access: ports.guest_access.clone(),
            access: ports.heard.access.clone(),
        },
        ports.heard.authorizer(context),
        context.clock.clone(),
    )
    .limiting_giving(ports.giving_feedback)
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let broadcaster = Broadcaster::new();
    let feedback = core(
        ports,
        context,
        context
            .teller(broadcaster.clone(), messaging::Topic::named("feedback"))
            .await?,
    );

    let rebuild_lists = RebuildLists::of(
        "rebuild-feedback-lists",
        FeedbackFeature::NAME,
        vec![
            Arc::new(FeedbackCatalogRebuild::new(
                feedback.clone(),
                ports.outbox.clone(),
                ports.transactions.clone(),
                context.clock.clone(),
            )),
            Arc::new(WatchCatalogRebuild::new(feedback.clone())),
        ],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );
    let start_rebuilds = rebuild_lists.on_request("start-feedback-rebuilds");

    let wired = Wired::serving(feedback_rest::router(feedback.clone()))
        .followed_live(vec![feedback_rest::topic(feedback.clone(), broadcaster)])
        .listening(vec![
            Arc::new(hearing.inboxed(CatalogueFeedbackListener::new(
                feedback.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(EraseOrphanedFeedbackListener::new(feedback.clone())),
            Arc::new(SettleLeftByWriterGoneListener::new(feedback.clone())),
            Arc::new(hearing.inboxed(CatalogueWatchesListener::new(feedback.clone()))),
            Arc::new(hearing.inboxed(WatchReadingCopiesMadeListener::new(feedback.clone()))),
            Arc::new(hearing.inboxed(WatchThreadsWrittenInListener::new(feedback.clone()))),
            Arc::new(StopWatchingDeletedThreadsListener::new(feedback.clone())),
            Arc::new(hearing.inboxed(RememberReadingCopiesListener::new(
                feedback.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(SweepFeedbackOfDeletedReadingCopyListener::new(
                feedback.clone(),
            )),
            Arc::new(hearing.inboxed(RememberAccountNamesListener::new(
                feedback.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(hearing.inboxed(RememberGuestNamesListener::new(feedback.clone()))),
            Arc::new(hearing.inboxed(RememberKnownProjectGuestsListener::new(feedback.clone()))),
            Arc::new(hearing.inboxed_effect(DropDraftsOfGuestsGoneListener::new(feedback.clone()))),
            Arc::new(
                hearing.inboxed_effect(EraseCommentsOfGuestsForgottenListener::new(
                    feedback.clone(),
                )),
            ),
            Arc::new(hearing.inboxed(LetGuestsGiveFeedbackListener::new(feedback.clone()))),
            Arc::new(DropDraftsOfDeletedAccountListener::new(feedback.clone())),
            Arc::new(EraseCommentsOfDeletedAccountListener::new(feedback.clone())),
            Arc::new(hearing.inboxed(RememberRolesListener::new(feedback.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(feedback.clone()))),
            Arc::new(start_rebuilds),
        ])
        .doing_chores(vec![
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-feedback",
                feedback.clone(),
                |feedback: FeedbackCore, before, at_most| async move {
                    feedback.forget_ended_feedback(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(DropDraftsOfClosedCopies {
                feedback: feedback.clone(),
            }),
            Arc::new(SettlePendingDrafts {
                feedback: feedback.clone(),
            }),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-feedback-tombstones",
                feedback,
                |feedback: FeedbackCore, before, at_most| async move {
                    feedback
                        .forget_tombstones_laid_before(before, at_most)
                        .await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-feedback-hearings", context.clock.clone())),
            Arc::new(ForgetOldTries::new(
                "forget-old-feedback-tries",
                ports.throttles.clone(),
                context.clock.clone(),
            )),
            Arc::new(rebuild_lists),
        ]);

    Ok(wired)
}

/// What the feedback feature keeps, in memory.
async fn kept_in_memory(
    context: &Context,
    snapshots: Option<&Snapshots>,
) -> Result<Ports, wiring::Unprepared> {
    let outbox = Arc::new(InMemoryOutbox::new(
        context.messaging.publisher.clone(),
        context.clock.clone(),
    ));
    let tombstones = InMemoryTombstones::new();
    let feedback = Arc::new(InMemoryFeedbackCatalog::new());
    let reading_copies = Arc::new(InMemoryKnownReadingCopies::new(tombstones.clone()));
    let pending_drafts = Arc::new(InMemoryPendingDraftCatalog::new());
    let drafts_dropped = Arc::new(InMemoryDraftsDropped::new(reading_copies.clone()));
    let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
    let guests = Arc::new(InMemoryKnownGuests::new(tombstones.clone()));
    let project_guests = Arc::new(InMemoryKnownProjectGuests::new(tombstones.clone()));
    let guest_access = Arc::new(InMemoryGuestAccess::new(tombstones.clone()));
    let events = InMemoryEventStore::enqueuing_to(outbox.clone(), feedback_messaging::message_for);
    let watches =
        InMemoryEventStore::enqueuing_to(outbox.clone(), feedback_messaging::watches_message_for);
    let watchers = Arc::new(InMemoryWatchCatalog::new());
    let tombstones = Arc::new(tombstones);
    let join = |part: &str, store: Arc<dyn Snapshotted>| {
        wiring::snapshots::join(
            snapshots,
            &format!("{}/{part}", FeedbackFeature::NAME),
            store,
        )
    };
    join("outbox", outbox.clone())?;
    join(
        "events",
        Arc::new(events.snapshotted(feedback_store::codec())),
    )?;
    join(
        "watches",
        Arc::new(watches.snapshotted(feedback_store::watches_codec())),
    )?;
    join("feedback", feedback.clone())?;
    join("reading-copies", reading_copies.clone())?;
    join("pending-drafts", pending_drafts.clone())?;
    join("drafts-dropped", drafts_dropped.clone())?;
    join("accounts", accounts.clone())?;
    join("guests", guests.clone())?;
    join("project-guests", project_guests.clone())?;
    join("guest-access", guest_access.clone())?;
    join("watchers", watchers.clone())?;
    join("tombstones", tombstones.clone())?;

    Ok(Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        feedback,
        reading_copies: ReadingCopyParts::of(reading_copies),
        pending_drafts,
        drafts_dropped,
        accounts: AccountParts::of(accounts),
        guests,
        project_guests,
        guest_access,
        events: Arc::new(events),
        watches: Arc::new(watches),
        watchers,
        tombstones,
        transactions: Arc::new(wiring::snapshots::transactions(snapshots)),
        heard: Heard::in_memory(FeedbackFeature::NAME, context, snapshots).await?,
        outbox,
        rebuilds: Arc::new(InMemoryRebuildRuns::new()),
        throttles: Arc::new(InMemoryThrottles::default()),
        giving_feedback: feedback_core::GIVING_FEEDBACK_ALLOWED,
    })
}

pub struct FeedbackFeature;

impl Feature for FeedbackFeature {
    const NAME: &'static str = "feedback";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        kept_in_memory(context, snapshots).await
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
            feedback_store::codec(),
            feedback_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            feedback: Arc::new(feedback_catalog::PostgresFeedbackCatalog::new(pool.clone())),
            reading_copies: ReadingCopyParts::of(Arc::new(
                readings_support::PostgresKnownReadingCopies::new(pool.clone()),
            )),
            pending_drafts: Arc::new(feedback_catalog::PostgresPendingDraftCatalog::new(
                pool.clone(),
            )),
            drafts_dropped: Arc::new(feedback_catalog::PostgresDraftsDropped::new(pool.clone())),
            accounts: AccountParts::of(Arc::new(accounts_support::PostgresAccountPeople::new(
                pool.clone(),
            ))),
            guests: Arc::new(feedback_catalog::PostgresKnownGuests::new(pool.clone())),
            project_guests: Arc::new(feedback_catalog::PostgresKnownProjectGuests::new(
                pool.clone(),
            )),
            guest_access: Arc::new(guests_support::PostgresGuestAccess::new(pool.clone())),
            events,
            watches: Arc::new(eventsourcing::PostgresEventStore::new(
                pool.clone(),
                feedback_store::watches_codec(),
                feedback_messaging::watches_message_for,
            )),
            watchers: Arc::new(feedback_catalog::PostgresWatchCatalog::new(pool.clone())),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            transactions,
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
            outbox,
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            throttles: Arc::new(limits::PostgresThrottles::new(pool)),
            giving_feedback: feedback_core::GIVING_FEEDBACK_ALLOWED,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            feedback_catalog::postgres::migrations(),
            limits::postgres::migrations(),
            accounts_support::postgres::migrations(),
            guests_support::postgres::migrations(),
            readings_support::postgres::migrations(),
            tombstones::postgres::migrations(),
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
            feedback_store::codec(),
            feedback_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            feedback: Arc::new(feedback_catalog::SqliteFeedbackCatalog::new(pool.clone())),
            reading_copies: ReadingCopyParts::of(Arc::new(
                readings_support::SqliteKnownReadingCopies::new(pool.clone()),
            )),
            pending_drafts: Arc::new(feedback_catalog::SqlitePendingDraftCatalog::new(
                pool.clone(),
            )),
            drafts_dropped: Arc::new(feedback_catalog::SqliteDraftsDropped::new(pool.clone())),
            accounts: AccountParts::of(Arc::new(accounts_support::SqliteAccountPeople::new(
                pool.clone(),
            ))),
            guests: Arc::new(feedback_catalog::SqliteKnownGuests::new(pool.clone())),
            project_guests: Arc::new(feedback_catalog::SqliteKnownProjectGuests::new(
                pool.clone(),
            )),
            guest_access: Arc::new(guests_support::SqliteGuestAccess::new(pool.clone())),
            events,
            watches: Arc::new(eventsourcing::SqliteEventStore::new(
                pool.clone(),
                feedback_store::watches_codec(),
                feedback_messaging::watches_message_for,
            )),
            watchers: Arc::new(feedback_catalog::SqliteWatchCatalog::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            transactions,
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
            outbox,
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            throttles: Arc::new(limits::SqliteThrottles::new(pool)),
            giving_feedback: feedback_core::GIVING_FEEDBACK_ALLOWED,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            feedback_catalog::sqlite::migrations(),
            limits::sqlite::migrations(),
            accounts_support::sqlite::migrations(),
            guests_support::sqlite::migrations(),
            readings_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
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
