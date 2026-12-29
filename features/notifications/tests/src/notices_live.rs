use std::sync::Arc;

use axum_test::TestServer;
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, InMemoryEventStore, Version};
use live::Broadcaster;
use live::testing::Subscriber;
use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
use notifications_core::{
    About, AccountParts, AddressKey, Channel, Channels, HearsProjects, InMemoryAccountPeople,
    InMemoryKnownProjects, KnownProjects, NoticeCatalog, NoticeId, NoticeSummary,
    NotificationStores, NotificationsCore, ProjectLink, ProjectParts, Recipient, Role,
};
use notifications_rest::{NoticeChanges, NotificationsTopic, TellingNotices, TellingProjects};
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

struct Told {
    notifications: NotificationsCore,
    broadcaster: Broadcaster<NoticeChanges>,
}

fn a_workbench() -> Told {
    let tombstones = InMemoryTombstones::new();
    let broadcaster = Broadcaster::new();
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let telling = Arc::new(TellingNotices::around(
        Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
        live::Teller::new(broadcaster.clone()),
    ));

    Told {
        notifications: NotificationsCore::new(
            NotificationStores {
                notice_store: Arc::new(InMemoryEventStore::new()),
                settings_store: Arc::new(InMemoryEventStore::new()),
                transactions: Arc::new(InMemoryTransactions::new()),
                catalog: telling.clone(),
                accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                    tombstones.clone(),
                ))),
                projects: ProjectParts::of(Arc::new(TellingProjects::around(
                    ProjectParts::of(projects),
                    telling,
                ))),
                tombstones: Arc::new(tombstones.clone()),
            },
            Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
            Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
            AddressKey::drawn(),
        ),
        broadcaster,
    }
}

impl Told {
    async fn following(&self, agent: Agent, about: &[(&str, &str)]) -> (TestServer, Subscriber) {
        let server = TestServer::builder().http_transport().build(
            live::live_socket(live::Topics::of(vec![Arc::new(NotificationsTopic::new(
                self.broadcaster.clone(),
            ))]))
            .served_as(agent),
        );
        let mut socket = Subscriber::on(&server).await;
        socket.subscribe("bell", "notifications", about).await;

        (server, socket)
    }

    async fn noted_and_listed(&self, account: &str, project: &str) -> NoticeId {
        let notice = self
            .notifications
            .note(
                None,
                Recipient::Account(AccountId::from(account)),
                About::RoleChanged {
                    project: ProjectLink::from(project),
                    role: Role::Author,
                    by: None,
                },
            )
            .await
            .expect("noting should succeed")
            .expect("its project is not deleted");
        self.notifications
            .catalogue(None, &notice)
            .await
            .expect("cataloguing should succeed");

        notice
    }
}

fn an_account(id: &str) -> Agent {
    Agent::Account(AccountId::from(id))
}

const MINE: &[(&str, &str)] = &[("mine", "true")];

#[tokio::test]
async fn an_account_is_told_each_change_to_its_own_notices_once_they_are_listed() {
    // given: bo and cy following their own notices
    let told = a_workbench();
    let (_bo_s, mut bo) = told.following(an_account("account_bo"), MINE).await;
    let (_cy_s, mut cy) = told.following(an_account("account_cy"), MINE).await;

    // when: a notice for bo is listed, dismissed and listed again
    let notice = told.noted_and_listed("account_bo", "project_1").await;
    let noted = bo.frame().await;
    told.notifications
        .dismiss(&notice.to_string(), None, &an_account("account_bo"))
        .await
        .expect("dismissing should succeed");
    told.notifications
        .catalogue(None, &notice)
        .await
        .expect("cataloguing should succeed");
    let dismissed = bo.frame().await;

    // then: bo is told of each change
    assert_eq!(noted["of"], notice.to_string());
    assert_eq!(dismissed["of"], notice.to_string());
    // and: cy of nothing
    cy.nothing().await;
}

#[tokio::test]
async fn a_deleted_project_tells_whoever_had_an_open_notice_about_it() {
    // given: listed notices for bo about one project and for cy about another
    let told = a_workbench();
    told.noted_and_listed("account_bo", "project_1").await;
    told.noted_and_listed("account_cy", "project_2").await;
    // and: both following their own notices
    let (_bo_s, mut bo) = told.following(an_account("account_bo"), MINE).await;
    let (_cy_s, mut cy) = told.following(an_account("account_cy"), MINE).await;

    // when: bo's project is deleted
    told.notifications
        .forget_project(None, "project_1", OffsetDateTime::UNIX_EPOCH)
        .await
        .expect("forgetting the project should succeed");

    // then: bo is told
    assert_eq!(
        bo.frame().await["of"],
        "project_1",
        "Bo's notice about it is listed no more, so Bo's bell asks again"
    );
    // and: cy is not
    cy.nothing().await;
}

#[tokio::test]
async fn only_an_account_follows_and_only_its_own() {
    // given: nothing noted yet
    let told = a_workbench();

    // when: an account asking for no scope, the local agent or the system follows notices
    for (agent, about) in [
        (an_account("account_bo"), &[][..]),
        (Agent::Local, MINE),
        (Agent::System, MINE),
    ] {
        let (_server, mut socket) = told.following(agent, about).await;

        // then: it finds nothing there
        assert_eq!(socket.ended().await, "not-there");
    }
}

fn a_notice_for_bo() -> NoticeSummary {
    NoticeSummary {
        id: NoticeId::generate(OffsetDateTime::UNIX_EPOCH),
        version: Version::of(1),
        account: Some(AccountId::from("account_bo")),
        about: About::RoleChanged {
            project: ProjectLink::from("project_1"),
            role: Role::Author,
            by: None,
        },
        channels: Channels::from([Channel::Bell]),
        noted_at: OffsetDateTime::UNIX_EPOCH,
        dismissed_at: None,
    }
}

#[tokio::test]
async fn nobody_is_told_of_a_notice_remembered_in_a_transaction_that_is_dropped() {
    let tombstones = InMemoryTombstones::new();
    // given: bo following his own notices
    let told = a_workbench();
    let telling = TellingNotices::around(
        Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
        live::Teller::new(told.broadcaster.clone()),
    );
    let (_bo_s, mut bo) = told.following(an_account("account_bo"), MINE).await;
    // and: a notice for him remembered in a transaction
    let transactions = InMemoryTransactions::new();
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    telling
        .remember(&mut transaction, &a_notice_for_bo())
        .await
        .expect("remembering should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: he is told nothing
    bo.nothing().await;
}

#[tokio::test]
async fn nobody_is_told_of_a_project_deleted_in_a_transaction_that_is_dropped() {
    let tombstones = InMemoryTombstones::new();
    // given: a notice for bo kept
    let told = a_workbench();
    let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let telling = Arc::new(TellingNotices::around(
        Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
        live::Teller::new(told.broadcaster.clone()),
    ));
    let deleting = TellingProjects::around(ProjectParts::of(projects), telling.clone());
    let transactions = InMemoryTransactions::new();
    let mut kept = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    telling
        .remember(&mut kept, &a_notice_for_bo())
        .await
        .expect("remembering should succeed");
    kept.finish().await.expect("finishing should succeed");
    // and: bo following his own notices
    let (_bo_s, mut bo) = told.following(an_account("account_bo"), MINE).await;
    // and: his notice's project deleted in a transaction
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    deleting
        .forget(&mut transaction, "project_1", OffsetDateTime::UNIX_EPOCH)
        .await
        .expect("forgetting the project should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: he is told nothing
    bo.nothing().await;
}
