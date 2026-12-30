use eventsourcing::{AccountId, Agent};
use inbox::Inboxed;
use invitations_core::ProjectNames;
use invitations_messaging::RememberProjectNamesListener;
use messaging::{Listener, Message, RoutingKey};
use projects_contract::{DELETED, DETAILS_CHANGED, RENAMED, RESTATED, RESTORED, STARTED, TRASHED};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use crate::wiring;
use crate::wiring::Wired;

fn a_message(routing: &str, version: u64, event: Value, at: OffsetDateTime) -> Message {
    eventpublishing::published(
        routing,
        "project",
        "project_loom",
        version,
        event,
        &Agent::Account(AccountId::from("account_ada")),
        at,
    )
}

fn a_start(version: u64, name: &str) -> Message {
    a_message(
        STARTED,
        version,
        json!({ "version": 0, "name": "STARTED", "project_name": name }),
        OffsetDateTime::UNIX_EPOCH,
    )
}

fn a_renaming(version: u64, name: &str) -> Message {
    a_message(
        RENAMED,
        version,
        json!({ "version": 0, "name": "RENAMED", "project_name": name }),
        OffsetDateTime::UNIX_EPOCH,
    )
}

fn a_deletion(version: u64, at: OffsetDateTime) -> Message {
    a_message(
        DELETED,
        version,
        json!({ "version": 0, "name": "DELETED" }),
        at,
    )
}

async fn named(wired: &Wired) -> Option<String> {
    wired
        .projects
        .name_of(None, "project_loom")
        .await
        .expect("asking should succeed")
}

async fn hearing(listener: &Inboxed<RememberProjectNamesListener>, messages: &[Message]) {
    for message in messages {
        listener
            .handle(message)
            .await
            .expect("the listener takes it in");
    }
}

#[tokio::test]
async fn a_project_is_known_by_the_name_it_was_started_with_and_then_by_its_newest() {
    // given: the listener remembering project names
    let wired = wiring::a_workbench();
    let listener = wiring::inboxed(RememberProjectNamesListener::new(
        wired.invitations.clone(),
        wired.outbox.clone(),
        wired.clock.clone(),
    ));
    // then: it hears a project started, renamed, deleted and told again
    for routing in [STARTED, RENAMED, DELETED, RESTATED] {
        assert!(listener.hears(&RoutingKey::parse(routing).expect("a declared key")));
    }

    // when: a project's start is heard
    hearing(&listener, &[a_start(1, "The Loom")]).await;
    // then: it is known by the name it started with
    assert_eq!(named(&wired).await.as_deref(), Some("The Loom"));

    // when: a rename and an older one heard late are heard
    hearing(
        &listener,
        &[
            a_renaming(3, "The Silent Loom"),
            a_renaming(2, "The Quiet Loom"),
        ],
    )
    .await;
    // then: it is known by the newest
    assert_eq!(
        named(&wired).await.as_deref(),
        Some("The Silent Loom"),
        "a rename heard late changes nothing"
    );
}

#[tokio::test]
async fn a_deleted_project_is_named_no_more_and_its_tombstone_kept_until_forgotten() {
    // given: the listener remembering project names
    let wired = wiring::a_workbench();
    let listener = wiring::inboxed(RememberProjectNamesListener::new(
        wired.invitations.clone(),
        wired.outbox.clone(),
        wired.clock.clone(),
    ));
    let gone = OffsetDateTime::UNIX_EPOCH + Duration::days(10);
    wired.clock.set(gone);

    // when: a project's start, its deletion and a rename heard late are heard
    hearing(
        &listener,
        &[
            a_start(1, "The Loom"),
            a_deletion(4, gone),
            a_renaming(3, "Late"),
        ],
    )
    .await;

    // then: it is named no more
    assert_eq!(named(&wired).await, None);
    // and: its tombstone is kept from its deletion until forgotten
    assert_eq!(
        wired
            .invitations
            .forget_tombstones_laid_before(gone, 10)
            .await
            .expect("forgetting should succeed"),
        0,
        "the tombstone was laid when the project's deletion was heard"
    );
    assert_eq!(
        wired
            .invitations
            .forget_tombstones_laid_before(gone + Duration::SECOND, 10)
            .await
            .expect("forgetting should succeed"),
        1
    );
}

#[tokio::test]
async fn what_tells_no_name_nor_a_deletion_is_refused() {
    // given: the listener remembering project names
    let wired = wiring::a_workbench();
    let listener = wiring::inboxed(RememberProjectNamesListener::new(
        wired.invitations.clone(),
        wired.outbox.clone(),
        wired.clock.clone(),
    ));

    // when: what tells no name nor a deletion is heard
    for unreadable in [
        a_message(
            DETAILS_CHANGED,
            2,
            json!({ "version": 0, "name": "DETAILS_CHANGED", "description": "" }),
            OffsetDateTime::UNIX_EPOCH,
        ),
        a_message(
            STARTED,
            1,
            json!({ "version": 0, "name": "STARTED" }),
            OffsetDateTime::UNIX_EPOCH,
        ),
    ] {
        // then: it is refused
        assert!(
            listener.handle(&unreadable).await.is_err(),
            "a message the listener cannot act on belongs among the refusals"
        );
    }
    // and: nothing is named
    assert_eq!(named(&wired).await, None);
}

#[tokio::test]
async fn whether_a_project_is_in_the_trash_is_left_to_access() {
    // given: the listener remembering project names
    let wired = wiring::a_workbench();
    let listener = wiring::inboxed(RememberProjectNamesListener::new(
        wired.invitations.clone(),
        wired.outbox.clone(),
        wired.clock.clone(),
    ));

    // expect: it hears neither a project trashed nor one restored
    assert!(
        !listener.hears(&RoutingKey::parse(TRASHED).expect("a declared key"))
            && !listener.hears(&RoutingKey::parse(RESTORED).expect("a declared key")),
        "access keeps whether a project is in the trash, as the standing listener hears it"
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
async fn a_project_told_again_is_known_by_the_name_told_and_named_no_more_once_told_deleted() {
    // given: the listener remembering project names, which knows an old name of the loom
    let wired = wiring::a_workbench();
    let listener = wiring::inboxed(RememberProjectNamesListener::new(
        wired.invitations.clone(),
        wired.outbox.clone(),
        wired.clock.clone(),
    ));
    hearing(&listener, &[a_start(1, "The Loom")]).await;

    // when: the loom is told again under the name it went by since
    hearing(
        &listener,
        &[restated(json!({
            "id": "project_loom",
            "version": 3,
            "standing": "kept",
            "name": "The Silent Loom",
            "in_the_trash": false,
        }))],
    )
    .await;

    // then: it is known by that name
    assert_eq!(named(&wired).await.as_deref(), Some("The Silent Loom"));

    // when: it is told again as deleted
    hearing(
        &listener,
        &[restated(
            json!({ "id": "project_loom", "version": 4, "standing": "deleted" }),
        )],
    )
    .await;

    // then: it is named no more
    assert_eq!(named(&wired).await, None);
}
