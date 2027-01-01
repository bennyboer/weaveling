use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use accounts_support::InMemoryAccountPeople;
use async_trait::async_trait;
use chores::{Chore, ChoreLeases, InMemoryChoreLeases};
use comments_catalog::{
    InMemoryCommentCatalog, InMemoryDraftsDropped, InMemoryKnownGuests, InMemoryKnownProjectGuests,
    InMemoryPendingDraftCatalog, InMemoryWatchCatalog,
};
use comments_core::{
    AccountParts, CommentCatalog, CommentEvent, CommentsCore, CommentsStores, DraftsDropped,
    KnownGuests, KnownProjectGuests, PendingDraftCatalog, ReadingCopyParts, Remembered,
    WatchCatalog, WatchesEvent,
};
use comments_messaging::{
    CatalogueCommentsListener, CatalogueWatchesListener, CommentCatalogRebuild,
    DropDraftsOfDeletedAccountListener, DropDraftsOfGuestsGoneListener,
    EraseCommentsOfDeletedAccountListener, EraseCommentsOfGuestsForgottenListener,
    EraseOrphanedCommentsListener, KeepOutlinesListener, LetGuestsCommentListener,
    RememberAccountNamesListener, RememberGuestNamesListener, RememberKnownProjectGuestsListener,
    RememberReadingCopiesListener, RememberRolesListener, RememberStandingListener,
    SettleLeftByWriterGoneListener, StopWatchingDeletedThreadsListener,
    SweepCommentsOfDeletedReadingCopyListener, WatchCatalogRebuild, WatchReadingCopiesMadeListener,
    WatchThreadsWrittenInListener,
};
use comments_rest::{GivenCommentChanges, TellingFollowers};
use eventsourcing::{EventStore, ForgetEndedStreams, InMemoryEventStore};
use guests_support::{InMemoryGuestAccess, KnownGuestAccess};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimit, Throttles};
use live::{Broadcaster, Teller};
use outbox::{InMemoryOutbox, Outbox};
use outline_support::{InMemoryKnownOutlines, KnownOutlines};
use readings_support::InMemoryKnownReadingCopies;
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns, RebuildStores};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use trash_keeping::{InMemoryTrash, PurgeTheTrash, Trash};
#[cfg(any(feature = "postgres", feature = "sqlite"))]
use wiring::EventSourced;
use wiring::snapshots::Snapshotted;
use wiring::{Context, Feature, Heard, Snapshots, Unprepared, Wired};

/// How many closed reading copies have their drafts dropped together, before the chore asks for more.
const CLOSED_EACH_BATCH: usize = 100;

/// Once an hour, drops the drafts left unsubmitted in the reading copies that closed, as nobody may submit them any more.
struct DropDraftsOfClosedCopies {
    comments: CommentsCore,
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
                .comments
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
    comments: CommentsCore,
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
                .comments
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
    pub comments: Arc<dyn CommentCatalog>,
    pub reading_copies: ReadingCopyParts,
    pub pending_drafts: Arc<dyn PendingDraftCatalog>,
    pub drafts_dropped: Arc<dyn DraftsDropped>,
    pub accounts: AccountParts,
    pub guests: Arc<dyn KnownGuests>,
    /// The works' sections, so comments can be narrowed to one.
    pub outlines: Arc<dyn KnownOutlines>,
    pub project_guests: Arc<dyn KnownProjectGuests>,
    pub guest_access: Arc<dyn KnownGuestAccess>,
    pub events: Arc<dyn EventStore<CommentEvent>>,
    pub watches: Arc<dyn EventStore<WatchesEvent>>,
    pub watchers: Arc<dyn WatchCatalog>,
    /// The tombstones the feature lays, its own and those of what it remembers of other features.
    pub tombstones: Arc<dyn Tombstones>,
    /// The trash the comments members delete wait in.
    pub trash: Arc<dyn Trash>,
    pub transactions: Arc<dyn Transactions>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its lists stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
    pub throttles: Arc<dyn Throttles>,
    /// How many comments one account or guest may give in each stretch of time.
    pub commenting: RateLimit,
}

/// The comments core over its ports, telling whoever follows its projects live through the teller.
pub fn core(ports: &Ports, context: &Context, teller: Teller<GivenCommentChanges>) -> CommentsCore {
    CommentsCore::new(
        CommentsStores {
            events: ports.events.clone(),
            comments: ports.comments.clone(),
            pending_drafts: ports.pending_drafts.clone(),
            drafts_dropped: ports.drafts_dropped.clone(),
            watches: ports.watches.clone(),
            watchers: ports.watchers.clone(),
            followers: Arc::new(TellingFollowers::new(teller)),
            tombstones: ports.tombstones.clone(),
            trash: ports.trash.clone(),
            transactions: ports.transactions.clone(),
            throttles: ports.throttles.clone(),
        },
        Remembered {
            reading_copies: ports.reading_copies.clone(),
            accounts: ports.accounts.clone(),
            guests: ports.guests.clone(),
            outlines: ports.outlines.clone(),
            project_guests: ports.project_guests.clone(),
            guest_access: ports.guest_access.clone(),
            access: ports.heard.access.clone(),
        },
        ports.heard.authorizer(context),
        context.clock.clone(),
    )
    .limiting_giving(ports.commenting)
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let broadcaster = Broadcaster::new();
    let comments = core(
        ports,
        context,
        context
            .teller(broadcaster.clone(), messaging::Topic::named("comments"))
            .await?,
    );

    let rebuild_lists = RebuildLists::of(
        "rebuild-comments-lists",
        CommentsFeature::NAME,
        vec![
            Arc::new(CommentCatalogRebuild::new(
                comments.clone(),
                ports.outbox.clone(),
                ports.transactions.clone(),
                context.clock.clone(),
            )),
            Arc::new(WatchCatalogRebuild::new(comments.clone())),
        ],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );
    let start_rebuilds = rebuild_lists.on_request("start-comments-rebuilds");

    let wired = Wired::serving(comments_rest::router(comments.clone()))
        .followed_live(vec![comments_rest::topic(comments.clone(), broadcaster)])
        .listening(vec![
            Arc::new(hearing.inboxed(CatalogueCommentsListener::new(
                comments.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(EraseOrphanedCommentsListener::new(comments.clone())),
            Arc::new(SettleLeftByWriterGoneListener::new(comments.clone())),
            Arc::new(hearing.inboxed(CatalogueWatchesListener::new(comments.clone()))),
            Arc::new(hearing.inboxed(WatchReadingCopiesMadeListener::new(comments.clone()))),
            Arc::new(hearing.inboxed(WatchThreadsWrittenInListener::new(comments.clone()))),
            Arc::new(StopWatchingDeletedThreadsListener::new(comments.clone())),
            Arc::new(hearing.inboxed(RememberReadingCopiesListener::new(
                comments.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(SweepCommentsOfDeletedReadingCopyListener::new(
                comments.clone(),
            )),
            Arc::new(hearing.inboxed(RememberAccountNamesListener::new(
                comments.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(hearing.inboxed(RememberGuestNamesListener::new(comments.clone()))),
            Arc::new(hearing.inboxed(RememberKnownProjectGuestsListener::new(comments.clone()))),
            Arc::new(hearing.inboxed(KeepOutlinesListener::new(comments.clone()))),
            Arc::new(hearing.inboxed_effect(DropDraftsOfGuestsGoneListener::new(comments.clone()))),
            Arc::new(
                hearing.inboxed_effect(EraseCommentsOfGuestsForgottenListener::new(
                    comments.clone(),
                )),
            ),
            Arc::new(hearing.inboxed(LetGuestsCommentListener::new(comments.clone()))),
            Arc::new(DropDraftsOfDeletedAccountListener::new(comments.clone())),
            Arc::new(EraseCommentsOfDeletedAccountListener::new(comments.clone())),
            Arc::new(hearing.inboxed(RememberRolesListener::new(comments.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(comments.clone()))),
            Arc::new(start_rebuilds),
        ])
        .doing_chores(vec![
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-comments",
                comments.clone(),
                |comments: CommentsCore, before, at_most| async move {
                    comments.forget_ended_comments(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(DropDraftsOfClosedCopies {
                comments: comments.clone(),
            }),
            Arc::new(SettlePendingDrafts {
                comments: comments.clone(),
            }),
            Arc::new(PurgeTheTrash::new(
                "purge-the-comments-trash",
                ports.trash.clone(),
                Arc::new(comments.clone()),
                context.clock.clone(),
            )),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-comments-tombstones",
                comments,
                |comments: CommentsCore, before, at_most| async move {
                    comments
                        .forget_tombstones_laid_before(before, at_most)
                        .await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-comments-hearings", context.clock.clone())),
            Arc::new(ForgetOldTries::new(
                "forget-old-comments-tries",
                ports.throttles.clone(),
                context.clock.clone(),
            )),
            Arc::new(rebuild_lists),
        ]);

    Ok(wired)
}

/// What the comments feature keeps, in memory.
async fn kept_in_memory(
    context: &Context,
    snapshots: Option<&Snapshots>,
) -> Result<Ports, wiring::Unprepared> {
    let outbox = Arc::new(InMemoryOutbox::new(
        context.messaging.publisher.clone(),
        context.clock.clone(),
    ));
    let tombstones = InMemoryTombstones::new();
    let comments = Arc::new(InMemoryCommentCatalog::new());
    let reading_copies = Arc::new(InMemoryKnownReadingCopies::new(tombstones.clone()));
    let pending_drafts = Arc::new(InMemoryPendingDraftCatalog::new());
    let drafts_dropped = Arc::new(InMemoryDraftsDropped::new(reading_copies.clone()));
    let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
    let guests = Arc::new(InMemoryKnownGuests::new(tombstones.clone()));
    let outlines = Arc::new(InMemoryKnownOutlines::new(tombstones.clone()));
    let project_guests = Arc::new(InMemoryKnownProjectGuests::new(tombstones.clone()));
    let guest_access = Arc::new(InMemoryGuestAccess::new(tombstones.clone()));
    let events = InMemoryEventStore::enqueuing_to(outbox.clone(), comments_messaging::message_for);
    let watches =
        InMemoryEventStore::enqueuing_to(outbox.clone(), comments_messaging::watches_message_for);
    let watchers = Arc::new(InMemoryWatchCatalog::new());
    let tombstones = Arc::new(tombstones);
    let trash = Arc::new(InMemoryTrash::new());
    let join = |part: &str, store: Arc<dyn Snapshotted>| {
        wiring::snapshots::join(
            snapshots,
            &format!("{}/{part}", CommentsFeature::NAME),
            store,
        )
    };
    join("outbox", outbox.clone())?;
    join(
        "events",
        Arc::new(events.snapshotted(comments_store::codec())),
    )?;
    join(
        "watches",
        Arc::new(watches.snapshotted(comments_store::watches_codec())),
    )?;
    join("comments", comments.clone())?;
    join("reading-copies", reading_copies.clone())?;
    join("pending-drafts", pending_drafts.clone())?;
    join("drafts-dropped", drafts_dropped.clone())?;
    join("accounts", accounts.clone())?;
    join("guests", guests.clone())?;
    join("outlines", outlines.clone())?;
    join("project-guests", project_guests.clone())?;
    join("guest-access", guest_access.clone())?;
    join("watchers", watchers.clone())?;
    join("tombstones", tombstones.clone())?;
    join("trash", trash.clone())?;

    Ok(Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        comments,
        reading_copies: ReadingCopyParts::of(reading_copies),
        pending_drafts,
        drafts_dropped,
        accounts: AccountParts::of(accounts),
        guests,
        outlines,
        project_guests,
        guest_access,
        events: Arc::new(events),
        watches: Arc::new(watches),
        watchers,
        tombstones,
        trash,
        transactions: Arc::new(wiring::snapshots::transactions(snapshots)),
        heard: Heard::in_memory(CommentsFeature::NAME, context, snapshots).await?,
        outbox,
        rebuilds: Arc::new(InMemoryRebuildRuns::new()),
        throttles: Arc::new(InMemoryThrottles::default()),
        commenting: comments_core::COMMENTING_ALLOWED,
    })
}

pub struct CommentsFeature;

impl Feature for CommentsFeature {
    const NAME: &'static str = "comments";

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
            comments_store::codec(),
            comments_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            comments: Arc::new(comments_catalog::PostgresCommentCatalog::new(pool.clone())),
            reading_copies: ReadingCopyParts::of(Arc::new(
                readings_support::PostgresKnownReadingCopies::new(pool.clone()),
            )),
            pending_drafts: Arc::new(comments_catalog::PostgresPendingDraftCatalog::new(
                pool.clone(),
            )),
            drafts_dropped: Arc::new(comments_catalog::PostgresDraftsDropped::new(pool.clone())),
            accounts: AccountParts::of(Arc::new(accounts_support::PostgresAccountPeople::new(
                pool.clone(),
            ))),
            guests: Arc::new(comments_catalog::PostgresKnownGuests::new(pool.clone())),
            outlines: Arc::new(outline_support::PostgresKnownOutlines::new(pool.clone())),
            project_guests: Arc::new(comments_catalog::PostgresKnownProjectGuests::new(
                pool.clone(),
            )),
            guest_access: Arc::new(guests_support::PostgresGuestAccess::new(pool.clone())),
            events,
            watches: Arc::new(eventsourcing::PostgresEventStore::new(
                pool.clone(),
                comments_store::watches_codec(),
                comments_messaging::watches_message_for,
            )),
            watchers: Arc::new(comments_catalog::PostgresWatchCatalog::new(pool.clone())),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            trash: Arc::new(trash_keeping::PostgresTrash::new(pool.clone())),
            transactions,
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
            outbox,
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            throttles: Arc::new(limits::PostgresThrottles::new(pool)),
            commenting: comments_core::COMMENTING_ALLOWED,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            comments_catalog::postgres::migrations(),
            limits::postgres::migrations(),
            accounts_support::postgres::migrations(),
            guests_support::postgres::migrations(),
            readings_support::postgres::migrations(),
            outline_support::postgres::migrations(),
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
            comments_store::codec(),
            comments_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            comments: Arc::new(comments_catalog::SqliteCommentCatalog::new(pool.clone())),
            reading_copies: ReadingCopyParts::of(Arc::new(
                readings_support::SqliteKnownReadingCopies::new(pool.clone()),
            )),
            pending_drafts: Arc::new(comments_catalog::SqlitePendingDraftCatalog::new(
                pool.clone(),
            )),
            drafts_dropped: Arc::new(comments_catalog::SqliteDraftsDropped::new(pool.clone())),
            accounts: AccountParts::of(Arc::new(accounts_support::SqliteAccountPeople::new(
                pool.clone(),
            ))),
            guests: Arc::new(comments_catalog::SqliteKnownGuests::new(pool.clone())),
            outlines: Arc::new(outline_support::SqliteKnownOutlines::new(pool.clone())),
            project_guests: Arc::new(comments_catalog::SqliteKnownProjectGuests::new(
                pool.clone(),
            )),
            guest_access: Arc::new(guests_support::SqliteGuestAccess::new(pool.clone())),
            events,
            watches: Arc::new(eventsourcing::SqliteEventStore::new(
                pool.clone(),
                comments_store::watches_codec(),
                comments_messaging::watches_message_for,
            )),
            watchers: Arc::new(comments_catalog::SqliteWatchCatalog::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            trash: Arc::new(trash_keeping::SqliteTrash::new(pool.clone())),
            transactions,
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
            outbox,
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            throttles: Arc::new(limits::SqliteThrottles::new(pool)),
            commenting: comments_core::COMMENTING_ALLOWED,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            comments_catalog::sqlite::migrations(),
            limits::sqlite::migrations(),
            accounts_support::sqlite::migrations(),
            guests_support::sqlite::migrations(),
            readings_support::sqlite::migrations(),
            outline_support::sqlite::migrations(),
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
        wire(ports, context).await
    }
}
