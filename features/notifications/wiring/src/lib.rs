mod claims;
mod forgetting;

use std::sync::Arc;

use chores::{ChoreLeases, InMemoryChoreLeases};
use eventsourcing::{EventStore, InMemoryEventStore};
use inbox::{Hearing, InMemoryInbox, Inbox};
use limits::RateLimiter;
use live::Broadcaster;
use mailing::Mailer;
use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
use notifications_core::{
    AccountParts, InMemoryAccountPeople, InMemoryKnownProjects, KnownBlocks, NoticeCatalog,
    NoticeEvent, NoticeMailing, NotificationStores, NotificationsCore, ProjectParts, SettingsEvent,
};
use notifications_messaging::{
    CatalogueNoticeListener, ForgetNoticesOfDeletedAccountListener,
    ForgetNoticesOfDeletedFeedbackListener, ForgetNoticesOfEndedGuestInvitationListener,
    ForgetNoticesOfEndedInvitationListener, ForgetNoticesOfForgottenGuestListener,
    MailNoticeListener, NoteFeedbackGivenListener, NoteGuestMentionedListener, NoteInvitedListener,
    NoteMentionedListener, NoteRoleChangedListener, NoteSharedWithYouListener,
    RememberBlocksListener, RememberLanguagesListener, RememberProjectNamesListener,
    RememberWhoSignedUpListener,
};
use notifications_rest::{NotificationsTopic, TellingNotices, TellingProjects};
use outbox::Outbox;
use rebuilds_support::{InMemoryRebuildRuns, Keeping, RebuildLists, RebuildRuns};
use tombstones::ForgetOldTombstones;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transactions;
use wiring::snapshots::Snapshotted;
use wiring::{Assembled, Context, EventSourced, Feature, Snapshots, Storage, Unprepared, Wired};

use crate::claims::RecordClaimsHeldTooLong;
use crate::forgetting::ForgetOldNotices;

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub accounts: AccountParts,
    pub projects: ProjectParts,
    pub events: Arc<dyn EventStore<NoticeEvent>>,
    pub settings: Arc<dyn EventStore<SettingsEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn NoticeCatalog>,
    pub blocks: Arc<dyn KnownBlocks>,
    pub tombstones: Arc<dyn Tombstones>,
    pub inbox: Arc<dyn Inbox>,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its copies stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
    /// How notices are mailed; none where the instance mails nothing.
    pub mailing: Option<NoticeMailing>,
}

pub fn core(ports: &Ports, context: &Context) -> NotificationsCore {
    mailing_as_set_up(
        NotificationsCore::new(
            NotificationStores {
                notice_store: ports.events.clone(),
                settings_store: ports.settings.clone(),
                transactions: ports.transactions.clone(),
                catalog: ports.catalog.clone(),
                accounts: ports.accounts.clone(),
                projects: ports.projects.clone(),
                tombstones: ports.tombstones.clone(),
            },
            ports.blocks.clone(),
            context.clock.clone(),
            context.secrets.address_key.clone(),
        ),
        ports,
    )
}

fn mailing_as_set_up(notifications: NotificationsCore, ports: &Ports) -> NotificationsCore {
    match &ports.mailing {
        Some(mailing) => notifications.mailing_notices(mailing.clone()),
        None => notifications,
    }
}

/// The feature assembled to mail notices through the mailer, their links leading to the address the instance
/// is served at, each mail counted in the instance's rate limit on mail to anyone.
/// Without that address, the instance mails no notices.
pub async fn assembled_notifications(
    storage: &Storage,
    context: &Context,
    mailer: Arc<dyn Mailer>,
    links_to: Option<String>,
    mail_limiter: RateLimiter,
) -> Result<Assembled, Unprepared> {
    let ports_kept = wiring::ports::<NotificationsFeature>(storage, context).await?;
    let ports = Ports {
        mailing: links_to
            .map(|public_url| NoticeMailing::through(mailer, &public_url, mail_limiter)),
        ..ports_kept
    };
    let wired = NotificationsFeature::wire(&ports, context).await?;

    Ok(Assembled {
        named: NotificationsFeature::NAME,
        outbox: Some(ports.outbox.clone()),
        routes: wired.routes,
        topics: wired.topics,
        listeners: wired.listeners,
        settling: wired.settling,
        chores: wired.chores,
        chore_leases: ports.chore_leases.clone(),
    })
}

pub async fn wire(ports: &Ports, context: &Context) -> Result<Wired, Unprepared> {
    let hearing = Hearing::new(ports.transactions.clone(), ports.inbox.clone());
    let broadcaster = Broadcaster::new();
    let telling = Arc::new(TellingNotices::around(
        ports.catalog.clone(),
        context
            .teller(
                broadcaster.clone(),
                messaging::Topic::named("notifications"),
            )
            .await?,
    ));
    let notifications = mailing_as_set_up(
        NotificationsCore::new(
            NotificationStores {
                notice_store: ports.events.clone(),
                settings_store: ports.settings.clone(),
                transactions: ports.transactions.clone(),
                catalog: telling.clone(),
                accounts: ports.accounts.clone(),
                projects: ProjectParts::of(Arc::new(TellingProjects::around(
                    ports.projects.clone(),
                    telling,
                ))),
                tombstones: ports.tombstones.clone(),
            },
            ports.blocks.clone(),
            context.clock.clone(),
            context.secrets.address_key.clone(),
        ),
        ports,
    );

    let rebuild_lists = RebuildLists::of(
        "rebuild-notification-lists",
        NotificationsFeature::NAME,
        Vec::new(),
        Keeping {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    )
    .copying(vec![Arc::new(notifications_messaging::PROJECT_NAMES)]);
    let start_rebuilds = rebuild_lists.on_request("start-notification-rebuilds");
    let finish_rebuilds = rebuild_lists.on_restated("finish-notification-rebuilds");

    let wired = Wired::serving(notifications_rest::router(notifications.clone()))
        .followed_live(vec![Arc::new(NotificationsTopic::new(broadcaster))])
        .listening(vec![
            Arc::new(hearing.inboxed(NoteRoleChangedListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteMentionedListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteFeedbackGivenListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteGuestMentionedListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteSharedWithYouListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteInvitedListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(CatalogueNoticeListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed_effect(MailNoticeListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(RememberWhoSignedUpListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(RememberLanguagesListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(RememberProjectNamesListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(RememberBlocksListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(ForgetNoticesOfDeletedAccountListener::new(
                notifications.clone(),
            ))),
            Arc::new(hearing.inboxed(ForgetNoticesOfDeletedFeedbackListener::new(
                notifications.clone(),
            ))),
            Arc::new(
                hearing.inboxed(ForgetNoticesOfEndedGuestInvitationListener::new(
                    notifications.clone(),
                )),
            ),
            Arc::new(hearing.inboxed(ForgetNoticesOfEndedInvitationListener::new(
                notifications.clone(),
            ))),
            Arc::new(hearing.inboxed(ForgetNoticesOfForgottenGuestListener::new(
                notifications.clone(),
            ))),
            Arc::new(start_rebuilds),
            Arc::new(finish_rebuilds),
        ])
        .doing_chores(vec![
            Arc::new(ForgetOldNotices::new(notifications.clone())),
            Arc::new(RecordClaimsHeldTooLong::new(notifications.clone())),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-notification-tombstones",
                notifications,
                |notifications: NotificationsCore, before, at_most| async move {
                    notifications
                        .forget_tombstones_laid_before(before, at_most)
                        .await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-notification-hearings", context.clock.clone())),
            Arc::new(rebuild_lists),
        ]);

    Ok(wired)
}

pub struct NotificationsFeature;

impl Feature for NotificationsFeature {
    const NAME: &'static str = "notifications";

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
            notifications_store::codec(),
            notifications_messaging::message_for,
            context,
            snapshots,
        )?;
        let tombstones = InMemoryTombstones::new();
        let settings = InMemoryEventStore::new();
        let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let catalog = Arc::new(InMemoryNoticeCatalog::new(tombstones.clone()));
        let blocks = Arc::new(InMemoryKnownBlocks::new(tombstones.clone()));
        let inbox = Arc::new(InMemoryInbox::new(context.clock.clone()));
        let kept: [(&str, Arc<dyn Snapshotted>); 7] = [
            (
                "settings",
                Arc::new(settings.snapshotted(notifications_store::settings_codec())),
            ),
            ("accounts", accounts.clone()),
            ("projects", projects.clone()),
            ("catalog", catalog.clone()),
            ("blocks", blocks.clone()),
            ("tombstones", Arc::new(tombstones.clone())),
            ("inbox", inbox.clone()),
        ];
        for (part, store) in kept {
            wiring::snapshots::join(snapshots, &format!("{}/{part}", Self::NAME), store)?;
        }

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            settings: Arc::new(settings),
            transactions,
            accounts: AccountParts::of(accounts),
            projects: ProjectParts::of(projects),
            catalog,
            blocks,
            tombstones: Arc::new(tombstones),
            inbox,
            rebuilds: Arc::new(InMemoryRebuildRuns::new()),
            outbox,
            mailing: None,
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
            notifications_store::codec(),
            notifications_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            settings: Arc::new(eventsourcing::PostgresEventStore::new(
                pool.clone(),
                notifications_store::settings_codec(),
                notifications_messaging::settings_message_for,
            )),
            transactions,
            accounts: AccountParts::of(Arc::new(accounts_support::PostgresAccountPeople::new(
                pool.clone(),
            ))),
            projects: ProjectParts::of(Arc::new(projects_support::PostgresKnownProjects::new(
                pool.clone(),
            ))),
            catalog: Arc::new(notifications_catalog::PostgresNoticeCatalog::new(
                pool.clone(),
            )),
            blocks: Arc::new(notifications_catalog::PostgresKnownBlocks::new(
                pool.clone(),
            )),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            inbox: Arc::new(inbox::PostgresInbox::new(context.clock.clone())),
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            outbox,
            mailing: None,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            notifications_catalog::postgres::migrations(),
            blocks_support::postgres::migrations(),
            accounts_support::postgres::migrations(),
            projects_support::postgres::migrations(),
            rebuilds_support::postgres::migrations(),
            tombstones::postgres::migrations(),
            inbox::postgres::migrations(),
        ]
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
            notifications_store::codec(),
            notifications_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            settings: Arc::new(eventsourcing::SqliteEventStore::new(
                pool.clone(),
                notifications_store::settings_codec(),
                notifications_messaging::settings_message_for,
            )),
            transactions,
            accounts: AccountParts::of(Arc::new(accounts_support::SqliteAccountPeople::new(
                pool.clone(),
            ))),
            projects: ProjectParts::of(Arc::new(projects_support::SqliteKnownProjects::new(
                pool.clone(),
            ))),
            catalog: Arc::new(notifications_catalog::SqliteNoticeCatalog::new(
                pool.clone(),
            )),
            blocks: Arc::new(notifications_catalog::SqliteKnownBlocks::new(pool.clone())),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            inbox: Arc::new(inbox::SqliteInbox::new(context.clock.clone())),
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            outbox,
            mailing: None,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            notifications_catalog::sqlite::migrations(),
            blocks_support::sqlite::migrations(),
            accounts_support::sqlite::migrations(),
            projects_support::sqlite::migrations(),
            rebuilds_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
            inbox::sqlite::migrations(),
        ]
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
    use wiring::Messaging;

    use clock::SystemClock;
    use messaging::{InMemoryDeliveries, InProcessDispatcher};

    use wiring::Secrets;

    use super::*;

    pub(super) fn a_context() -> Context {
        Context {
            clock: Arc::new(SystemClock),
            messaging: Messaging::in_process(Arc::new(InProcessDispatcher::queueing_to(Arc::new(
                InMemoryDeliveries::new(),
            )))),
            with_accounts: false,
            secrets: Secrets::drawn(),
        }
    }

    #[tokio::test]
    async fn the_feature_notes_lists_names_tells_live_and_forgets_old_notices_tombstones_and_hearings()
     {
        // given: what the feature is wired with
        let context = a_context();

        // when: it is wired
        let wired = NotificationsFeature::wire(
            &NotificationsFeature::in_memory(&context, None)
                .await
                .expect("the ports should be ready"),
            &context,
        )
        .await
        .expect("the feature should be wired");

        // then: it notes, lists and names through its listeners
        let named: Vec<String> = wired
            .listeners
            .iter()
            .map(|listener| listener.named().as_str().to_owned())
            .collect();
        assert_eq!(
            named,
            [
                "note-role-changed",
                "note-mentioned",
                "note-feedback-given",
                "note-guest-mentioned",
                "note-shared-with-you",
                "note-invited",
                "catalogue-notice",
                "mail-notice",
                "notifications-remember-who-signed-up",
                "notifications-remember-languages",
                "notifications-remember-project-names",
                "notifications-remember-blocks",
                "forget-notices-of-deleted-account",
                "forget-notices-of-deleted-feedback",
                "forget-notices-of-ended-guest-invitation",
                "forget-notices-of-ended-invitation",
                "forget-notices-of-forgotten-guest",
                "start-notification-rebuilds",
                "finish-notification-rebuilds"
            ]
        );
        // and: tells live through its topic
        assert_eq!(
            wired
                .topics
                .iter()
                .map(|topic| topic.named())
                .collect::<Vec<_>>(),
            ["notifications"]
        );
        // and: forgets old notices, tombstones and hearings, records claims held too long and rebuilds its copies, as chores
        assert_eq!(
            wired
                .chores
                .iter()
                .map(|chore| chore.named())
                .collect::<Vec<_>>(),
            [
                "forget-old-notices",
                "record-claims-held-too-long",
                "forget-old-notification-tombstones",
                "forget-old-notification-hearings",
                "rebuild-notification-lists"
            ]
        );
    }

    #[cfg(any(feature = "postgres", feature = "sqlite"))]
    pub(super) async fn the_list_keeps_a_noted_notice(ports: &Ports) {
        use eventsourcing::AccountId;
        use notifications_core::{About, Channel, ProjectLink, Recipient, Role};

        let notifications = core(ports, &a_context());
        let bo = AccountId::from("account_bo");

        let notice = notifications
            .note(
                None,
                Recipient::Account(bo.clone()),
                About::RoleChanged {
                    project: ProjectLink::from("project_1"),
                    role: Role::Author,
                    by: Some(AccountId::from("account_ada")),
                },
            )
            .await
            .expect("noting should succeed")
            .expect("its project is not deleted");
        notifications
            .catalogue(None, &notice)
            .await
            .expect("cataloguing should succeed");

        let open = ports
            .catalog
            .open_for(&bo, Channel::Bell, 100)
            .await
            .expect("listing should succeed");
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].id, notice);
    }

    #[cfg(any(feature = "postgres", feature = "sqlite"))]
    pub(super) async fn the_settings_chosen_are_kept(ports: &Ports) {
        use eventsourcing::{AccountId, Agent};
        use notifications_core::{Channel, Channels, NoticeKind};

        let bo = Agent::Account(AccountId::from("account_bo"));
        core(ports, &a_context())
            .choose_channels(
                NoticeKind::RoleChanged,
                Channels::from([Channel::Mail]),
                &bo,
            )
            .await
            .expect("choosing should succeed");

        let kept = core(ports, &a_context())
            .settings_of(&bo)
            .await
            .expect("reading should succeed");
        assert_eq!(
            kept.channels_for(NoticeKind::RoleChanged),
            Channels::from([Channel::Mail])
        );
    }
}

#[cfg(all(test, feature = "postgres"))]
mod postgres_tests {
    use test_harness::PostgresFixture;

    use super::*;

    #[tokio::test]
    async fn every_part_of_the_schema_lays_down_beside_the_others_again_and_keeps_notices_and_settings()
     {
        // given: a database of its own
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("notifications").await;

        // when: every part of the schema is laid down twice
        for _ in 0..2 {
            for schema in NotificationsFeature::postgres_schema() {
                schema
                    .run(&pool)
                    .await
                    .expect("each part keeps a ledger of its own, so none mistakes another's 0001");
            }
        }

        // then: the list keeps a noted notice
        let ports = NotificationsFeature::on_postgres(pool.clone(), &super::tests::a_context())
            .await
            .expect("wiring should succeed");
        super::tests::the_list_keeps_a_noted_notice(&ports).await;
        // and: the settings chosen are kept
        super::tests::the_settings_chosen_are_kept(&ports).await;
        // and: in the database
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM notices")
            .fetch_one(&pool)
            .await
            .expect("counting should succeed");
        assert_eq!(
            kept, 1,
            "the list is kept in the feature's database, not in memory"
        );

        fixture.cleanup().await;
    }
}

#[cfg(all(test, feature = "sqlite"))]
mod sqlite_tests {
    use test_harness::SqliteFixture;

    use super::*;

    #[tokio::test]
    async fn every_part_of_the_schema_lays_down_beside_the_others_again_and_keeps_notices_and_settings()
     {
        // given: a database of its own
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("notifications").await;

        // when: every part of the schema is laid down twice
        for _ in 0..2 {
            for schema in NotificationsFeature::sqlite_schema() {
                schema
                    .run(&pool)
                    .await
                    .expect("each part keeps a ledger of its own, so none mistakes another's 0001");
            }
        }

        // then: the list keeps a noted notice
        let ports = NotificationsFeature::on_sqlite(pool.clone(), &super::tests::a_context())
            .await
            .expect("wiring should succeed");
        super::tests::the_list_keeps_a_noted_notice(&ports).await;
        // and: the settings chosen are kept
        super::tests::the_settings_chosen_are_kept(&ports).await;
        // and: in the database
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM notices")
            .fetch_one(&pool)
            .await
            .expect("counting should succeed");
        assert_eq!(
            kept, 1,
            "the list is kept in the feature's database, not in memory"
        );

        fixture.cleanup().await;
    }
}
