use std::sync::Arc;

use accounts_contract::{LANGUAGE_CHOSEN, SIGNED_UP, SIGNED_UP_BY_INVITATION};
use clock::FixedClock;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent, InMemoryEventStore};
use inbox::{InMemoryInbox, Inboxed};
use messaging::{Listener, Message, RoutingKey};
use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
use notifications_core::{
    About, AccountLanguages, AccountParts, AccountPeople, AddressKey, InMemoryAccountPeople,
    InMemoryKnownProjects, NotificationStores, NotificationsCore, Person, ProjectLink,
    ProjectNames, ProjectParts, Recipient, Role,
};
use notifications_messaging::{
    RememberLanguagesListener, RememberProjectNamesListener, RememberWhoSignedUpListener,
};
use projects_contract::{DELETED, DETAILS_CHANGED, RENAMED, RESTATED, STARTED};
use serde_json::{Value, json};
use speech::Language;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;

struct Naming {
    known_projects: Arc<InMemoryKnownProjects>,
    accounts: Arc<InMemoryAccountPeople>,
    notifications: NotificationsCore,
    people: Inboxed<RememberWhoSignedUpListener>,
    languages: Inboxed<RememberLanguagesListener>,
    projects: Inboxed<RememberProjectNamesListener>,
}

fn a_workbench() -> Naming {
    let tombstones = InMemoryTombstones::new();
    let known_projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
    let catalog = Arc::new(InMemoryNoticeCatalog::new(tombstones.clone()));
    let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
    let notifications = NotificationsCore::new(
        NotificationStores {
            notice_store: Arc::new(InMemoryEventStore::new()),
            settings_store: Arc::new(InMemoryEventStore::new()),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog,
            accounts: AccountParts::of(accounts.clone()),
            projects: ProjectParts::of(known_projects.clone()),
            tombstones: Arc::new(tombstones.clone()),
        },
        Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
        Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        AddressKey::drawn(),
    );

    Naming {
        accounts,
        people: Inboxed::new(
            RememberWhoSignedUpListener::new(notifications.clone()),
            Arc::new(InMemoryTransactions::new()),
            Arc::new(InMemoryInbox::new(Arc::new(FixedClock::new(
                OffsetDateTime::UNIX_EPOCH,
            )))),
        ),
        languages: Inboxed::new(
            RememberLanguagesListener::new(notifications.clone()),
            Arc::new(InMemoryTransactions::new()),
            Arc::new(InMemoryInbox::new(Arc::new(FixedClock::new(
                OffsetDateTime::UNIX_EPOCH,
            )))),
        ),
        projects: Inboxed::new(
            RememberProjectNamesListener::new(notifications.clone()),
            Arc::new(InMemoryTransactions::new()),
            Arc::new(InMemoryInbox::new(Arc::new(FixedClock::new(
                OffsetDateTime::UNIX_EPOCH,
            )))),
        ),
        notifications,
        known_projects,
    }
}

fn a_message(key: &str, kind: &str, id: &str, version: u64, body: Value) -> Message {
    eventpublishing::published(
        key,
        kind,
        id,
        version,
        body,
        &Agent::System,
        OffsetDateTime::UNIX_EPOCH,
    )
}

fn a_sign_up(key: &str, name: &str) -> Message {
    let event = if key == SIGNED_UP {
        "SIGNED_UP"
    } else {
        "SIGNED_UP_BY_INVITATION"
    };

    a_message(
        key,
        "account",
        "account_ada",
        1,
        json!({ "version": 0, "name": event, "personal": { "name": name, "email": "ada@example.com" } }),
    )
}

fn a_project_change(key: &str, event: &str, version: u64, name: &str) -> Message {
    a_message(
        key,
        "project",
        "project_1",
        version,
        json!({ "version": 0, "name": event, "project_name": name }),
    )
}

fn a_language_chosen(version: u64, language: &str) -> Message {
    a_message(
        LANGUAGE_CHOSEN,
        "account",
        "account_ada",
        version,
        json!({ "version": 0, "name": "LANGUAGE_CHOSEN", "language": language }),
    )
}

async fn language_spoken(naming: &Naming) -> Option<Language> {
    naming
        .accounts
        .language_of(None, &AccountId::from("account_ada"))
        .await
        .expect("asking should succeed")
}

async fn person_named(naming: &Naming) -> Vec<Person> {
    naming
        .accounts
        .people(None, &[AccountId::from("account_ada")])
        .await
        .expect("asking should succeed")
}

async fn project_named(naming: &Naming) -> Option<String> {
    naming
        .known_projects
        .name_of(None, "project_1")
        .await
        .expect("asking should succeed")
}

#[tokio::test]
async fn whoever_signs_up_either_way_is_known_by_their_name_and_address() {
    // given: either way of signing up
    for key in [SIGNED_UP, SIGNED_UP_BY_INVITATION] {
        // and: the listeners remembering names
        let naming = a_workbench();

        // when: a sign-up is heard
        naming
            .people
            .handle(&a_sign_up(key, "Ada Lovelace"))
            .await
            .expect("remembering should succeed");

        // then: whoever signed up is known by name and address
        assert_eq!(
            person_named(&naming).await,
            vec![Person {
                account: AccountId::from("account_ada"),
                name: "Ada Lovelace".to_owned(),
                email: EmailAddress::new("ada@example.com").expect("an address is fine"),
            }]
        );
    }
}

#[tokio::test]
async fn a_project_is_known_by_the_name_it_started_with_and_then_by_its_newest() {
    // given: the listeners remembering names
    let naming = a_workbench();

    // when: a project's start, a rename and an older rename heard late are heard
    for message in [
        a_project_change(STARTED, "STARTED", 1, "Shared"),
        a_project_change(RENAMED, "RENAMED", 3, "Shared Again"),
        a_project_change(RENAMED, "RENAMED", 2, "Between"),
    ] {
        naming
            .projects
            .handle(&message)
            .await
            .expect("remembering should succeed");
    }

    // then: it is known by the newest name
    assert_eq!(
        project_named(&naming).await.as_deref(),
        Some("Shared Again")
    );
}

#[tokio::test]
async fn an_account_is_known_by_the_newest_language_it_chose() {
    // given: the listeners remembering names
    let naming = a_workbench();

    // when: two languages chosen are heard, the older one late
    for message in [a_language_chosen(4, "de"), a_language_chosen(3, "fr")] {
        naming
            .languages
            .handle(&message)
            .await
            .expect("remembering should succeed");
    }

    // then: the account is known to speak the newer one
    assert_eq!(language_spoken(&naming).await, Some(Language::German));
}

#[tokio::test]
async fn a_language_weaveling_does_not_speak_belongs_among_the_refusals() {
    // given: the listeners remembering names
    let naming = a_workbench();

    // when: a language Weaveling does not speak is heard
    let heard = naming.languages.handle(&a_language_chosen(2, "it")).await;

    // then: it is refused
    assert!(heard.is_err());
    // and: no language is known
    assert_eq!(language_spoken(&naming).await, None);
}

#[tokio::test]
async fn what_tells_no_name_belongs_among_the_refusals() {
    // given: the listeners remembering names
    let naming = a_workbench();

    // then: a sign-up telling no name is refused
    assert!(
        naming
            .people
            .handle(&a_message(
                SIGNED_UP,
                "account",
                "account_ada",
                2,
                json!({ "version": 0, "name": "EMAIL_VERIFIED" }),
            ))
            .await
            .is_err()
    );
    // and: a project's change telling no name is refused
    assert!(
        naming
            .projects
            .handle(&a_message(
                STARTED,
                "project",
                "project_1",
                2,
                json!({ "version": 0, "name": "DETAILS_CHANGED", "language": null, "quotation": null, "description": "" }),
            ))
            .await
            .is_err()
    );
    // and: nobody is named
    assert!(person_named(&naming).await.is_empty());
    // and: no project is named
    assert_eq!(project_named(&naming).await, None);
}

#[test]
fn sign_ups_and_projects_named_or_deleted_are_heard() {
    // given: the listeners remembering names
    let naming = a_workbench();
    let heard = |listener: &dyn Listener, key: &str| {
        listener.hears(&RoutingKey::parse(key).expect("a declared key"))
    };

    // then: they hear sign-ups either way
    assert!(heard(&naming.people, SIGNED_UP));
    assert!(heard(&naming.people, SIGNED_UP_BY_INVITATION));
    // and: projects started, renamed and deleted
    assert!(heard(&naming.projects, STARTED));
    assert!(heard(&naming.projects, RENAMED));
    assert!(heard(&naming.projects, DELETED));
    // and: not a project's details changed
    assert!(!heard(&naming.projects, DETAILS_CHANGED));
}

#[tokio::test]
async fn a_deleted_project_is_named_no_more_and_a_role_changed_in_it_later_notes_nothing() {
    // given: the listeners remembering names
    let naming = a_workbench();
    // when: a project's start, its deletion and a rename heard late are heard
    for message in [
        a_project_change(STARTED, "STARTED", 1, "Shared"),
        a_message(
            DELETED,
            "project",
            "project_1",
            2,
            json!({ "version": 0, "name": "DELETED" }),
        ),
        a_project_change(RENAMED, "RENAMED", 3, "Heard late"),
    ] {
        naming
            .projects
            .handle(&message)
            .await
            .expect("each is taken in");
    }

    // and: a role changed in it is noted
    let noted = naming
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_bo")),
            About::RoleChanged {
                project: ProjectLink::from("project_1"),
                role: Role::Reader,
                by: None,
            },
        )
        .await
        .expect("noting nothing is no failure");

    // then: it is named no more
    assert_eq!(project_named(&naming).await, None);
    // and: nothing is noted
    assert_eq!(
        noted, None,
        "the members' change may be heard after the project's deletion, and tells nothing then"
    );
}

fn restated(told: Value) -> Message {
    Message::opening(
        RoutingKey::parse(RESTATED).expect("a declared key"),
        told,
        OffsetDateTime::UNIX_EPOCH,
    )
}

#[tokio::test]
async fn a_project_told_again_is_known_by_the_name_told_and_no_more_once_told_deleted() {
    // given: the listeners remembering names, which know an old name of a project
    let naming = a_workbench();
    naming
        .projects
        .handle(&a_project_change(STARTED, "STARTED", 1, "Shared"))
        .await
        .expect("remembering should succeed");

    // when: the project is told again under the name it went by since
    naming
        .projects
        .handle(&restated(json!({
            "id": "project_1",
            "version": 3,
            "standing": "kept",
            "name": "Shared Again",
            "in_the_trash": false,
        })))
        .await
        .expect("remembering should succeed");

    // then: it is known by that name
    assert_eq!(
        project_named(&naming).await.as_deref(),
        Some("Shared Again")
    );

    // when: it is told again as deleted
    naming
        .projects
        .handle(&restated(
            json!({ "id": "project_1", "version": 4, "standing": "deleted" }),
        ))
        .await
        .expect("forgetting should succeed");

    // then: it is known no more
    assert_eq!(project_named(&naming).await, None);
}
