use std::sync::Arc;

use clock::FixedClock;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, InMemoryEventStore, Version};
use inbox::{InMemoryInbox, Inboxed};
use messaging::{Listener, RoutingKey};
use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
use notifications_contract::{DELIVERED, DISMISSED, NOT_DELIVERED, NOTED};
use notifications_core::{
    About, AccountParts, AddressKey, Channel, InMemoryAccountPeople, KIND, NoticeEvent, NoticeId,
    NotificationStores, NotificationsCore, ProjectLink, Recipient, Role,
};
use notifications_core::{InMemoryKnownProjects, ProjectParts};
use notifications_messaging::CatalogueNoticeListener;
use time::{Duration, OffsetDateTime};
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;

const NOTED_AT: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

struct Listed {
    store: Arc<InMemoryEventStore<NoticeEvent>>,
    clock: Arc<FixedClock>,
    notifications: NotificationsCore,
    listener: Inboxed<CatalogueNoticeListener>,
}

fn a_workbench() -> Listed {
    let tombstones = InMemoryTombstones::new();
    let store = Arc::new(InMemoryEventStore::new());
    let clock = Arc::new(FixedClock::new(NOTED_AT));
    let notifications = NotificationsCore::new(
        NotificationStores {
            notice_store: store.clone(),
            settings_store: Arc::new(InMemoryEventStore::new()),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
            accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
            projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(tombstones.clone()))),
            tombstones: Arc::new(tombstones.clone()),
        },
        Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
        clock.clone(),
        AddressKey::drawn(),
    );

    Listed {
        listener: Inboxed::new(
            CatalogueNoticeListener::new(notifications.clone()),
            Arc::new(InMemoryTransactions::new()),
            Arc::new(InMemoryInbox::new(clock.clone())),
        ),
        notifications,
        clock,
        store,
    }
}

fn bo() -> Agent {
    Agent::Account(AccountId::from("account_bo"))
}

fn made_an_author() -> About {
    About::RoleChanged {
        project: ProjectLink::from("project_1"),
        role: Role::Author,
        by: Some(AccountId::from("account_ada")),
    }
}

async fn hearing(listed: &Listed, notice: &NoticeId, version: u64) {
    let recorded = listed
        .store
        .read_from(None, &AggregateId::from(notice), KIND, Version::of(version))
        .await
        .expect("reading should succeed")
        .into_iter()
        .next()
        .expect("the change was recorded");
    let message = notifications_messaging::message_for(&recorded).expect("the change is published");

    listed
        .listener
        .handle(&message)
        .await
        .expect("cataloguing should succeed");
}

#[tokio::test]
async fn a_noted_notice_is_listed_for_its_account_alone_until_it_is_dismissed() {
    // given: a notice noted for bo
    let listed = a_workbench();
    let notice = listed
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_bo")),
            made_an_author(),
        )
        .await
        .expect("noting should succeed")
        .expect("its project is not deleted");
    // and: an hour gone by
    listed.clock.set(NOTED_AT + Duration::hours(1));

    // when: its noting is heard
    hearing(&listed, &notice, 1).await;
    // and: bo's open notices are read
    let open = listed
        .notifications
        .open_for(&bo(), Channel::Bell)
        .await
        .expect("listing should succeed");
    // then: nobody else's hold it
    for agent in [
        Agent::Account(AccountId::from("account_ada")),
        Agent::System,
        Agent::Local,
    ] {
        assert!(
            listed
                .notifications
                .open_for(&agent, Channel::Bell)
                .await
                .expect("listing should succeed")
                .is_empty()
        );
    }
    // when: bo dismisses it and that is heard
    listed
        .notifications
        .dismiss(&notice.to_string(), None, &bo())
        .await
        .expect("dismissing should succeed");
    hearing(&listed, &notice, 2).await;

    // then: bo's held it, as noted
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].id, notice);
    assert_eq!(open[0].about, made_an_author());
    assert_eq!(
        open[0].noted_at, NOTED_AT,
        "when it was noted, not when it was listed"
    );
    // and: it is listed no more
    assert!(
        listed
            .notifications
            .open_for(&bo(), Channel::Bell)
            .await
            .expect("listing should succeed")
            .is_empty(),
        "dismissed, it is listed no more"
    );
}

#[tokio::test]
async fn a_notice_tried_by_mail_is_listed_as_it_now_stands_and_dismissed_from_the_list() {
    // given: a notice noted for bo, heard by the list
    let listed = a_workbench();
    let notice = listed
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_bo")),
            made_an_author(),
        )
        .await
        .expect("noting should succeed")
        .expect("its project is not deleted");
    hearing(&listed, &notice, 1).await;

    // when: it is tried by mail afterwards, and that is heard
    listed
        .notifications
        .deliver_by_mail(&notice)
        .await
        .expect("delivering should succeed");
    hearing(&listed, &notice, 2).await;

    // then: the list holds it as it now stands
    let open = listed
        .notifications
        .open_for(&bo(), Channel::Bell)
        .await
        .expect("listing should succeed");
    assert_eq!(open[0].version, Version::of(2));
    // and: bo dismisses it at the version listed
    listed
        .notifications
        .dismiss(&notice.to_string(), Some(open[0].version), &bo())
        .await
        .expect("dismissing at the version listed should succeed");
}

#[test]
fn the_list_hears_every_change_to_a_notice() {
    // given: the list's listener
    let listener = a_workbench().listener;

    // then: it hears every change to a notice
    for key in [NOTED, DISMISSED, DELIVERED, NOT_DELIVERED] {
        assert!(listener.hears(&RoutingKey::parse(key).expect("a declared key")));
    }
}
