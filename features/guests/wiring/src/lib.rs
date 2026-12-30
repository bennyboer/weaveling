mod forgetting;

use std::sync::Arc;

use accounts_support::InMemoryAccountPeople;
use authorizing::Authorizer;
use chores::{ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, InMemoryEventStore};
use guests_catalog::{
    InMemoryGuestCatalog, InMemoryGuestInvitationCatalog, InMemoryGuestSessions,
    InMemoryKnownBlocks, InMemoryKnownProjectGuestCatalog, InMemoryPendingGuestInvitations,
};
use guests_core::{
    AccountParts, Guards, GuestCatalog, GuestEvent, GuestInvitationCatalog, GuestInvitationEvent,
    GuestMailing, GuestSessions, GuestStores, GuestTries, GuestsCore, KnownBlocks,
    KnownProjectGuestCatalog, KnownProjectGuestEvent, PendingGuestInvitations, ProjectParts,
    ReadingCopyParts, Remembered,
};
use guests_messaging::{
    CatalogueGuestInvitationListener, CatalogueGuestListener, CatalogueKnownProjectGuestListener,
    ContactKnownProjectGuestListener, GuestCatalogRebuild, GuestInvitationCatalogRebuild,
    KnownProjectGuestCatalogRebuild, RememberAccountNamesListener, RememberMailBlocksListener,
    RememberProjectNamesListener, RememberReadingCopiesListener, RememberRolesListener,
    RememberStandingListener, RenameKnownProjectGuestListener, SendPendingInvitationsListener,
    TellMentionedGuestsListener,
};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimit, RateLimiter, Throttles};
use mailing::Mailer;
use outbox::{InMemoryOutbox, Outbox};
use projects_support::InMemoryKnownProjects;
use readings_support::InMemoryKnownReadingCopies;
use rebuilds_support::{InMemoryRebuildRuns, RebuildRuns, RebuildStores};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
use wiring::EventSourced;

pub use guests_rest::RecognisingGuests;
use wiring::snapshots::Snapshotted;
use wiring::{Assembled, Context, Feature, Heard, Snapshots, Storage, Unprepared, Wired};

use crate::forgetting::{
    DeleteEndedGuestInvitations, DropPendingGuestInvitations, ForgetDeletedGuestInvitations,
    ForgetInactiveGuests, ForgetRunOutGuestSessions, ForgetUncontactedKnownGuests,
    SettleGuestsShutOuts,
};

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub invitations: Arc<dyn GuestInvitationCatalog>,
    pub accounts: AccountParts,
    pub projects: ProjectParts,
    pub reading_copies: ReadingCopyParts,
    pub guests: Arc<dyn GuestCatalog>,
    pub known_project_guests: Arc<dyn KnownProjectGuestCatalog>,
    pub sessions: Arc<dyn GuestSessions>,
    pub invitation_events: Arc<dyn EventStore<GuestInvitationEvent>>,
    pub guest_events: Arc<dyn EventStore<GuestEvent>>,
    pub known_project_guest_events: Arc<dyn EventStore<KnownProjectGuestEvent>>,
    pub throttles: Arc<dyn Throttles>,
    /// The blocks the guests keep: only those of an address that blocks every mail from the instance.
    pub blocks: Arc<dyn KnownBlocks>,
    pub pending: Arc<dyn PendingGuestInvitations>,
    /// The tombstones the feature lays, its own and those of what it remembers of other features.
    pub tombstones: Arc<dyn Tombstones>,
    /// How guests are mailed; none where the instance mails nothing to guests.
    pub mailing: Option<GuestMailing>,
    /// How many people one account may invite in each stretch of time.
    pub inviting: RateLimit,
    /// How many tries each guard lets in free, before each further one waits.
    pub tries: GuestTries,
    pub transactions: Arc<dyn Transactions>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its lists and copies stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
}

pub fn core(ports: &Ports, context: &Context) -> GuestsCore {
    let authorizer: Arc<dyn Authorizer> = Arc::new(ports.heard.access.clone());

    let guests = GuestsCore::new(
        GuestStores {
            invitation_store: ports.invitation_events.clone(),
            guest_store: ports.guest_events.clone(),
            known_project_guest_store: ports.known_project_guest_events.clone(),
            invitations: ports.invitations.clone(),
            guests: ports.guests.clone(),
            known_project_guests: ports.known_project_guests.clone(),
            pending: ports.pending.clone(),
            sessions: ports.sessions.clone(),
            tombstones: ports.tombstones.clone(),
            transactions: ports.transactions.clone(),
        },
        Remembered {
            accounts: ports.accounts.clone(),
            projects: ports.projects.clone(),
            reading_copies: ports.reading_copies.clone(),
            access: ports.heard.access.clone(),
            blocks: ports.blocks.clone(),
        },
        Guards {
            authorizer,
            throttles: ports.throttles.clone(),
            address_key: context.secrets.address_key.clone(),
        },
        context.clock.clone(),
    );

    let guests = guests
        .limiting_invitations(ports.inviting)
        .limiting_tries(ports.tries);
    match &ports.mailing {
        Some(mailing) => guests.mailing_guests(mailing.clone()),
        None => guests,
    }
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let guests = core(ports, context);

    let project_copy = guests_messaging::PROJECT_NAMES.rebuilt_with(
        GuestsFeature::NAME,
        vec![
            Arc::new(GuestInvitationCatalogRebuild::new(guests.clone())),
            Arc::new(GuestCatalogRebuild::new(guests.clone())),
            Arc::new(KnownProjectGuestCatalogRebuild::new(guests.clone())),
        ],
        RebuildStores {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    );

    Wired::serving(guests_rest::router(guests.clone()))
        .listening(vec![
            Arc::new(hearing.inboxed(CatalogueGuestInvitationListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(CatalogueGuestListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(CatalogueKnownProjectGuestListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(ContactKnownProjectGuestListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RenameKnownProjectGuestListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberReadingCopiesListener::new(
                guests.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(SendPendingInvitationsListener::new(guests.clone())),
            Arc::new(hearing.inboxed(RememberAccountNamesListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberProjectNamesListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberRolesListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberMailBlocksListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(TellMentionedGuestsListener::new(
                guests.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(project_copy.start),
            Arc::new(project_copy.finish),
        ])
        .doing_chores(vec![
            Arc::new(DeleteEndedGuestInvitations::new(guests.clone())),
            Arc::new(ForgetDeletedGuestInvitations::new(guests.clone())),
            Arc::new(DropPendingGuestInvitations::new(guests.clone())),
            Arc::new(SettleGuestsShutOuts::new(guests.clone())),
            Arc::new(ForgetUncontactedKnownGuests::new(guests.clone())),
            Arc::new(ForgetInactiveGuests::new(guests.clone())),
            Arc::new(ForgetRunOutGuestSessions::new(
                guests.clone(),
                context.clock.clone(),
            )),
            Arc::new(ForgetOldTries::new(
                "forget-old-guests-tries",
                ports.throttles.clone(),
                context.clock.clone(),
            )),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-guests-tombstones",
                guests.clone(),
                |guests: GuestsCore, before, at_most| async move {
                    guests.forget_tombstones_laid_before(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-guests-hearings", context.clock.clone())),
            Arc::new(project_copy.chore),
        ])
}

/// What the guests feature keeps, in memory: the invitations' events and the guests', through one outbox.
async fn kept_in_memory(
    context: &Context,
    snapshots: Option<&Snapshots>,
) -> Result<Ports, wiring::Unprepared> {
    let outbox = Arc::new(InMemoryOutbox::new(
        context.messaging.publisher.clone(),
        context.clock.clone(),
    ));
    let tombstones = InMemoryTombstones::new();
    let invitations = Arc::new(InMemoryGuestInvitationCatalog::new(tombstones.clone()));
    let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let reading_copies = Arc::new(InMemoryKnownReadingCopies::new(tombstones.clone()));
    let guests = Arc::new(InMemoryGuestCatalog::new(tombstones.clone()));
    let known_project_guests = Arc::new(InMemoryKnownProjectGuestCatalog::new(tombstones.clone()));
    let sessions = Arc::new(InMemoryGuestSessions::new());
    let invitation_events =
        InMemoryEventStore::enqueuing_to(outbox.clone(), guests_messaging::message_for);
    let guest_events =
        InMemoryEventStore::enqueuing_to(outbox.clone(), guests_messaging::guest_message_for);
    let known_project_guest_events = InMemoryEventStore::enqueuing_to(
        outbox.clone(),
        guests_messaging::known_project_guest_message_for,
    );
    let blocks = Arc::new(InMemoryKnownBlocks::new(tombstones.clone()));
    let pending = Arc::new(InMemoryPendingGuestInvitations::new());
    let kept: [(&str, Arc<dyn Snapshotted>); 14] = [
        ("invitations", invitations.clone()),
        ("accounts", accounts.clone()),
        ("projects", projects.clone()),
        ("reading-copies", reading_copies.clone()),
        ("guests", guests.clone()),
        ("known-project-guests", known_project_guests.clone()),
        ("sessions", sessions.clone()),
        (
            "invitation-events",
            Arc::new(invitation_events.snapshotted(guests_store::codec())),
        ),
        (
            "guest-events",
            Arc::new(guest_events.snapshotted(guests_store::guest_codec())),
        ),
        (
            "known-project-guest-events",
            Arc::new(
                known_project_guest_events.snapshotted(guests_store::known_project_guest_codec()),
            ),
        ),
        ("blocks", blocks.clone()),
        ("pending", pending.clone()),
        ("tombstones", Arc::new(tombstones.clone())),
        ("outbox", outbox.clone()),
    ];
    for (part, store) in kept {
        wiring::snapshots::join(snapshots, &format!("{}/{part}", GuestsFeature::NAME), store)?;
    }

    Ok(Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        invitations,
        accounts: AccountParts::of(accounts),
        projects: ProjectParts::of(projects),
        reading_copies: ReadingCopyParts::of(reading_copies),
        guests,
        known_project_guests,
        sessions,
        invitation_events: Arc::new(invitation_events),
        guest_events: Arc::new(guest_events),
        known_project_guest_events: Arc::new(known_project_guest_events),
        throttles: Arc::new(InMemoryThrottles::default()),
        blocks,
        pending,
        tombstones: Arc::new(tombstones),
        mailing: None,
        inviting: guests_core::INVITING_GUESTS_ALLOWED,
        tries: guests_core::GUEST_TRIES,
        transactions: Arc::new(wiring::snapshots::transactions(snapshots)),
        heard: Heard::in_memory(GuestsFeature::NAME, context, snapshots).await?,
        rebuilds: Arc::new(InMemoryRebuildRuns::new()),
        outbox,
    })
}

/// The guests feature, assembled, and what recognises a guest signed in, for the service to know who calls.
pub struct AssembledGuests {
    pub assembled: Assembled,
    pub recognising: RecognisingGuests,
}

/// What guests' own links are counted under, across the instance, each hour.
const MAILING_GUEST_LINKS: &str = "mailing-guest-links";

/// Guests mailed their own links through the mailer, leading to the address the instance is served at,
/// at most so many each hour across the instance, counted in the throttles given.
/// The rate limit is the guests' own, as whoever holds a link causes these mails, apart from the mail of accounts.
pub fn mailing(
    mailer: Arc<dyn Mailer>,
    public_url: &str,
    allowed: RateLimit,
    throttles: Arc<dyn Throttles>,
) -> GuestMailing {
    GuestMailing::through(mailer, public_url).counted_in(RateLimiter::new(
        MAILING_GUEST_LINKS,
        allowed,
        throttles,
    ))
}

/// The guests feature, assembled to mail guests their own links through the instance's mailer,
/// leading to the address the instance is served at, if it knows it, at most so many each hour.
pub async fn assembled_guests(
    storage: &Storage,
    context: &Context,
    mailer: Arc<dyn Mailer>,
    links_to: Option<String>,
    guest_links: RateLimit,
    inviting: RateLimit,
    tries: GuestTries,
) -> Result<AssembledGuests, Unprepared> {
    let ports_kept = wiring::ports::<GuestsFeature>(storage, context).await?;
    let kept = ports_kept;
    let ports = Ports {
        mailing: links_to.map(|public_url| {
            crate::mailing(mailer, &public_url, guest_links, kept.throttles.clone())
        }),
        inviting,
        tries,
        ..kept
    };
    let wired = GuestsFeature::wire(&ports, context).await?;
    let recognising = RecognisingGuests::new(core(&ports, context));

    Ok(AssembledGuests {
        assembled: Assembled {
            named: GuestsFeature::NAME,
            outbox: Some(ports.outbox.clone()),
            routes: wired.routes,
            topics: wired.topics,
            listeners: wired.listeners,
            settling: wired.settling,
            chores: wired.chores,
            chore_leases: ports.chore_leases.clone(),
        },
        recognising,
    })
}

pub struct GuestsFeature;

impl Feature for GuestsFeature {
    const NAME: &'static str = "guests";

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
            guests_store::codec(),
            guests_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            invitations: Arc::new(guests_catalog::PostgresGuestInvitationCatalog::new(
                pool.clone(),
            )),
            accounts: AccountParts::of(Arc::new(accounts_support::PostgresAccountPeople::new(
                pool.clone(),
            ))),
            projects: ProjectParts::of(Arc::new(projects_support::PostgresKnownProjects::new(
                pool.clone(),
            ))),
            reading_copies: ReadingCopyParts::of(Arc::new(
                readings_support::PostgresKnownReadingCopies::new(pool.clone()),
            )),
            guests: Arc::new(guests_catalog::PostgresGuestCatalog::new(pool.clone())),
            known_project_guests: Arc::new(guests_catalog::PostgresKnownProjectGuestCatalog::new(
                pool.clone(),
            )),
            sessions: Arc::new(guests_catalog::PostgresGuestSessions::new(pool.clone())),
            invitation_events: events,
            guest_events: Arc::new(eventsourcing::PostgresEventStore::new(
                pool.clone(),
                guests_store::guest_codec(),
                guests_messaging::guest_message_for,
            )),
            known_project_guest_events: Arc::new(eventsourcing::PostgresEventStore::new(
                pool.clone(),
                guests_store::known_project_guest_codec(),
                guests_messaging::known_project_guest_message_for,
            )),
            throttles: Arc::new(limits::PostgresThrottles::new(pool.clone())),
            blocks: Arc::new(guests_catalog::PostgresKnownBlocks::new(pool.clone())),
            pending: Arc::new(guests_catalog::PostgresPendingGuestInvitations::new(
                pool.clone(),
            )),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            mailing: None,
            inviting: guests_core::INVITING_GUESTS_ALLOWED,
            tries: guests_core::GUEST_TRIES,
            transactions,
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
            guests_catalog::postgres::migrations(),
            limits::postgres::migrations(),
            accounts_support::postgres::migrations(),
            projects_support::postgres::migrations(),
            rebuilds_support::postgres::migrations(),
            readings_support::postgres::migrations(),
            blocks_support::postgres::migrations(),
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
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_sqlite(
            &pool,
            guests_store::codec(),
            guests_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            invitations: Arc::new(guests_catalog::SqliteGuestInvitationCatalog::new(
                pool.clone(),
            )),
            accounts: AccountParts::of(Arc::new(accounts_support::SqliteAccountPeople::new(
                pool.clone(),
            ))),
            projects: ProjectParts::of(Arc::new(projects_support::SqliteKnownProjects::new(
                pool.clone(),
            ))),
            reading_copies: ReadingCopyParts::of(Arc::new(
                readings_support::SqliteKnownReadingCopies::new(pool.clone()),
            )),
            guests: Arc::new(guests_catalog::SqliteGuestCatalog::new(pool.clone())),
            known_project_guests: Arc::new(guests_catalog::SqliteKnownProjectGuestCatalog::new(
                pool.clone(),
            )),
            sessions: Arc::new(guests_catalog::SqliteGuestSessions::new(pool.clone())),
            invitation_events: events,
            guest_events: Arc::new(eventsourcing::SqliteEventStore::new(
                pool.clone(),
                guests_store::guest_codec(),
                guests_messaging::guest_message_for,
            )),
            known_project_guest_events: Arc::new(eventsourcing::SqliteEventStore::new(
                pool.clone(),
                guests_store::known_project_guest_codec(),
                guests_messaging::known_project_guest_message_for,
            )),
            throttles: Arc::new(limits::SqliteThrottles::new(pool.clone())),
            blocks: Arc::new(guests_catalog::SqliteKnownBlocks::new(pool.clone())),
            pending: Arc::new(guests_catalog::SqlitePendingGuestInvitations::new(
                pool.clone(),
            )),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            mailing: None,
            inviting: guests_core::INVITING_GUESTS_ALLOWED,
            tries: guests_core::GUEST_TRIES,
            transactions,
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
            guests_catalog::sqlite::migrations(),
            limits::sqlite::migrations(),
            accounts_support::sqlite::migrations(),
            projects_support::sqlite::migrations(),
            rebuilds_support::sqlite::migrations(),
            readings_support::sqlite::migrations(),
            blocks_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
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
    use clock::FixedClock;
    use messaging::FakePublisher;
    use time::OffsetDateTime;
    use wiring::Messaging;

    use wiring::Secrets;

    use super::*;

    #[tokio::test]
    async fn the_feature_lists_invitations_and_hears_reading_copies_names_and_who_may_invite_guests()
     {
        // given: what the feature is wired with
        let context = Context {
            with_accounts: true,
            clock: Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
            messaging: Messaging::in_process(Arc::new(FakePublisher::default())),
            secrets: Secrets::drawn(),
        };

        // when: it is wired
        let wired = GuestsFeature::wire(
            &GuestsFeature::in_memory(&context, None)
                .await
                .expect("the ports should be ready"),
            &context,
        )
        .await
        .expect("the feature should be wired");

        // then: it hears the invitations to contact known guests, the guests renamed, the reading copies and its own word to invite those waiting for one,
        // the accounts' names, the roles, the projects' standing,
        // the addresses that block mail, the members gone and the guests mentioned, and the rebuilds of its lists and its copy of the project names
        let named: Vec<String> = wired
            .listeners
            .iter()
            .map(|listener| listener.named().as_str().to_owned())
            .collect();
        assert_eq!(
            named,
            [
                "catalogue-guest-invitation",
                "catalogue-guest",
                "catalogue-known-project-guest",
                "guests-contact-known-project-guests",
                "guests-rename-known-project-guests",
                "guests-remember-reading-copies",
                "guests-send-pending-invitations",
                "guests-remember-account-names",
                "guests-remember-project-names",
                "guests-remember-roles",
                "guests-remember-standing",
                "guests-remember-mail-blocks",
                "guests-tell-mentioned-guests",
                "start-guest-rebuilds",
                "finish-guest-rebuilds",
            ]
        );
        // and: deletes the invitations ended long ago, forgets those deleted long ago, drops those waiting too long for their copy and rebuilds its lists and copies, as chores
        assert_eq!(
            wired
                .chores
                .iter()
                .map(|chore| chore.named())
                .collect::<Vec<_>>(),
            [
                "delete-ended-guest-invitations",
                "forget-deleted-guest-invitations",
                "drop-pending-guest-invitations",
                "settle-guests-shut-outs",
                "forget-uncontacted-known-guests",
                "forget-inactive-guests",
                "forget-run-out-guest-sessions",
                "forget-old-guests-tries",
                "forget-old-guests-tombstones",
                "forget-old-guests-hearings",
                "rebuild-guest-lists"
            ]
        );
    }
}
