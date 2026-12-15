mod forgetting;

use std::sync::Arc;

use chores::ForgetOldTombstones;
use eventsourcing::{EventStore, InMemoryEventStore};
use inbox::{Hearing, InMemoryInbox, Inbox};
use live::Broadcaster;
use mailing::Mailer;
use notifications_catalog::{InMemoryAddressKeys, InMemoryKeptBlocks, InMemoryNoticeCatalog};
use notifications_core::{
    AddressKeys, KeptBlocks, NoticeCatalog, NoticeEvent, NoticeMailing, NotificationsCore,
    SettingsEvent, UnsubscriptionEvent,
};
use notifications_messaging::{
    CatalogueNoticeListener, ForgetNoticesOfDeletedAccountListener,
    ForgetNoticesOfDeletedFeedbackListener, ForgetNoticesOfEndedGuestInvitationListener,
    ForgetNoticesOfEndedInvitationListener, MailNoticeListener, NoteGuestMentionedListener,
    NoteInvitedListener, NoteMentionedListener, NoteRoleChangedListener, NoteSharedWithYouListener,
    RememberBlocksListener, RememberLanguagesListener, RememberProjectNamesListener,
    RememberWhoSignedUpListener,
};
use notifications_rest::{NotificationsTopic, TellingNotices};
use outbox::Outbox;
use throttling::HourlyCap;
use transacting::Transactions;
use wiring::{Assembled, Context, EventSourced, Feature, Storage, Unprepared, Wired};

use crate::forgetting::{ForgetOldNotices, ForgetOldUnsubscriptions};

pub struct Ports {
    pub events: Arc<dyn EventStore<NoticeEvent>>,
    pub settings: Arc<dyn EventStore<SettingsEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn NoticeCatalog>,
    pub kept_blocks: Arc<dyn KeptBlocks>,
    pub inbox: Arc<dyn Inbox>,
    pub outbox: Arc<dyn Outbox>,
    /// How notices are mailed; none where the instance mails nothing.
    pub mailing: Option<NoticeMailing>,
    pub unsubscriptions: Arc<dyn EventStore<UnsubscriptionEvent>>,
    pub address_keys: Arc<dyn AddressKeys>,
}

pub fn core(ports: &Ports, context: &Context) -> NotificationsCore {
    mailing_as_set_up(
        NotificationsCore::new(
            ports.events.clone(),
            ports.settings.clone(),
            ports.unsubscriptions.clone(),
            ports.transactions.clone(),
            ports.catalog.clone(),
            ports.kept_blocks.clone(),
            context.clock.clone(),
            ports.address_keys.clone(),
        ),
        ports,
    )
}

/// Draws the address key before anything runs, so asking for it later only reads it.
/// A first draw inside a listener's transaction would wait on SQLite's one writer.
async fn init_address_key(ports: &Ports) -> Result<(), Unprepared> {
    ports
        .address_keys
        .key()
        .await
        .map_err(|failure| Unprepared::Unreachable {
            database: NotificationsFeature::NAME.to_owned(),
            why: failure.to_string(),
        })?;

    Ok(())
}

fn mailing_as_set_up(notifications: NotificationsCore, ports: &Ports) -> NotificationsCore {
    match &ports.mailing {
        Some(mailing) => notifications.mailing_notices(mailing.clone()),
        None => notifications,
    }
}

/// The feature assembled to mail notices through the mailer, their links leading to the address the instance
/// is served at, each mail counted in the instance's hourly cap on mail to anyone.
/// Without that address, the instance mails no notices.
pub async fn assembled_notifications(
    storage: &Storage,
    context: &Context,
    mailer: Arc<dyn Mailer>,
    links_to: Option<String>,
    mail_cap: HourlyCap,
) -> Result<Assembled, Unprepared> {
    let ports = Ports {
        mailing: links_to.map(|public_url| NoticeMailing::through(mailer, &public_url, mail_cap)),
        ..wiring::ports::<NotificationsFeature>(storage, context).await?
    };
    crate::init_address_key(&ports).await?;
    let wired = NotificationsFeature::wire(&ports, context);

    Ok(Assembled {
        outbox: Some(ports.outbox.clone()),
        routes: wired.routes,
        topics: wired.topics,
        listeners: wired.listeners,
        settling: wired.settling,
        chores: wired.chores,
    })
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = Hearing::new(ports.transactions.clone(), ports.inbox.clone());
    let broadcaster = Broadcaster::new();
    let notifications = mailing_as_set_up(
        NotificationsCore::new(
            ports.events.clone(),
            ports.settings.clone(),
            ports.unsubscriptions.clone(),
            ports.transactions.clone(),
            Arc::new(TellingNotices::around(
                ports.catalog.clone(),
                broadcaster.clone(),
            )),
            ports.kept_blocks.clone(),
            context.clock.clone(),
            ports.address_keys.clone(),
        ),
        ports,
    );

    Wired::serving(notifications_rest::router(notifications.clone()))
        .followed_live(vec![Arc::new(NotificationsTopic::new(broadcaster))])
        .listening(vec![
            Arc::new(hearing.inboxed(NoteRoleChangedListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteMentionedListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteGuestMentionedListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteSharedWithYouListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(NoteInvitedListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(CatalogueNoticeListener::new(notifications.clone()))),
            Arc::new(hearing.inboxed(MailNoticeListener::new(notifications.clone()))),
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
        ])
        .doing_chores(vec![
            Arc::new(ForgetOldNotices::new(notifications.clone())),
            Arc::new(ForgetOldUnsubscriptions::new(notifications.clone())),
            Arc::new(ForgetOldTombstones::new(
                "forget-old-notification-tombstones",
                chores::tombstones_by(move |before, at_most| {
                    let notifications = notifications.clone();
                    async move {
                        notifications
                            .forget_tombstones_laid_before(before, at_most)
                            .await
                    }
                }),
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-notification-hearings", context.clock.clone())),
        ])
}

pub struct NotificationsFeature;

impl Feature for NotificationsFeature {
    const NAME: &'static str = "notifications";

    type Ports = Ports;

    fn in_memory(context: &Context) -> Ports {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::in_memory(notifications_messaging::message_for, context);

        Ports {
            events,
            settings: Arc::new(InMemoryEventStore::new()),
            transactions,
            catalog: Arc::new(InMemoryNoticeCatalog::new()),
            kept_blocks: Arc::new(InMemoryKeptBlocks::new()),
            inbox: Arc::new(InMemoryInbox::new(context.clock.clone())),
            outbox,
            mailing: None,
            unsubscriptions: Arc::new(InMemoryEventStore::new()),
            address_keys: Arc::new(InMemoryAddressKeys::new()),
        }
    }

    #[cfg(feature = "postgres")]
    fn on_postgres(pool: sqlx::PgPool, context: &Context) -> Result<Ports, wiring::Unprepared> {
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
            events,
            settings: Arc::new(eventsourcing::PostgresEventStore::new(
                pool.clone(),
                notifications_store::settings_codec(),
                notifications_messaging::settings_message_for,
            )),
            transactions,
            catalog: Arc::new(notifications_catalog::PostgresNoticeCatalog::new(
                pool.clone(),
            )),
            kept_blocks: Arc::new(notifications_catalog::PostgresKeptBlocks::new(pool.clone())),
            inbox: Arc::new(inbox::PostgresInbox::new(context.clock.clone())),
            outbox,
            mailing: None,
            unsubscriptions: Arc::new(eventsourcing::PostgresEventStore::new(
                pool.clone(),
                notifications_store::unsubscription_codec(),
                notifications_messaging::unsubscription_message_for,
            )),
            address_keys: Arc::new(notifications_catalog::PostgresAddressKeys::new(
                pool.clone(),
            )),
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            notifications_catalog::postgres::migrations(),
            inbox::postgres::migrations(),
        ]
    }

    #[cfg(feature = "sqlite")]
    fn on_sqlite(pool: sqlx::SqlitePool, context: &Context) -> Result<Ports, wiring::Unprepared> {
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
            events,
            settings: Arc::new(eventsourcing::SqliteEventStore::new(
                pool.clone(),
                notifications_store::settings_codec(),
                notifications_messaging::settings_message_for,
            )),
            transactions,
            catalog: Arc::new(notifications_catalog::SqliteNoticeCatalog::new(
                pool.clone(),
            )),
            kept_blocks: Arc::new(notifications_catalog::SqliteKeptBlocks::new(pool.clone())),
            inbox: Arc::new(inbox::SqliteInbox::new(context.clock.clone())),
            outbox,
            mailing: None,
            unsubscriptions: Arc::new(eventsourcing::SqliteEventStore::new(
                pool.clone(),
                notifications_store::unsubscription_codec(),
                notifications_messaging::unsubscription_message_for,
            )),
            address_keys: Arc::new(notifications_catalog::SqliteAddressKeys::new(pool.clone())),
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            notifications_catalog::sqlite::migrations(),
            inbox::sqlite::migrations(),
        ]
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    fn wire(ports: &Ports, context: &Context) -> Wired {
        wire(ports, context)
    }
}

#[cfg(test)]
mod tests {

    use clock::SystemClock;
    use messaging::{InMemoryDeliveries, InProcessDispatcher};

    use wiring::Secrets;

    use super::*;

    pub(super) fn a_context() -> Context {
        Context {
            clock: Arc::new(SystemClock),
            publisher: Arc::new(InProcessDispatcher::queueing_to(Arc::new(
                InMemoryDeliveries::new(),
            ))),
            with_accounts: false,
            secrets: Secrets::drawn(),
        }
    }

    #[test]
    fn the_feature_notes_lists_names_tells_live_and_forgets_old_notices_unsubscriptions_tombstones_and_hearings()
     {
        // given: what the feature is wired with
        let context = a_context();

        // when: it is wired
        let wired =
            NotificationsFeature::wire(&NotificationsFeature::in_memory(&context), &context);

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
                "forget-notices-of-ended-invitation"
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
        // and: forgets old notices, unsubscriptions, tombstones and hearings as chores
        assert_eq!(
            wired
                .chores
                .iter()
                .map(|chore| chore.named())
                .collect::<Vec<_>>(),
            [
                "forget-old-notices",
                "forget-old-unsubscriptions",
                "forget-old-notification-tombstones",
                "forget-old-notification-hearings"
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
            .open_for(&bo, Channel::Bell)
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
