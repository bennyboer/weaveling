use blocks_core::{BlockedFrom, BlockedSubject, BlocksError, ProjectLink};
use blocks_messaging::RememberProjectsListener;
use eventsourcing::{AccountId, Agent};
use inbox::Inboxed;
use messaging::{Listener, Message, RoutingKey};
use projects_contract::{DELETED, DETAILS_CHANGED, RENAMED, RESTATED, STARTED, TRASHED};
use projects_support::ProjectNames;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use crate::wiring;
use crate::wiring::{Wired, ada};

const THE_MILL: &str = "project_mill";

fn a_message(routing: &str, version: u64, event: Value, at: OffsetDateTime) -> Message {
    eventpublishing::published(
        routing,
        "project",
        THE_MILL,
        version,
        event,
        &Agent::Account(AccountId::from("account_grace")),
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

fn listening(wired: &Wired) -> Inboxed<RememberProjectsListener> {
    wiring::inboxed(RememberProjectsListener::new(
        wired.blocks.clone(),
        wired.outbox.clone(),
        wired.clock.clone(),
    ))
}

async fn hearing(listener: &Inboxed<RememberProjectsListener>, messages: &[Message]) {
    for message in messages {
        listener
            .handle(message)
            .await
            .expect("the listener takes it in");
    }
}

async fn name_of_the_mill(wired: &Wired) -> Option<String> {
    wired
        .projects
        .name_of(None, THE_MILL)
        .await
        .expect("the name is read")
}

#[tokio::test]
async fn a_project_heard_started_is_known_by_its_name_and_then_by_its_newest() {
    // given: the listener remembering projects
    let wired = wiring::a_workbench().await;
    let listener = crate::projects_heard::listening(&wired);
    // then: it hears a project started, renamed, deleted and told again
    for routing in [STARTED, RENAMED, DELETED, RESTATED] {
        assert!(listener.hears(&RoutingKey::parse(routing).expect("a declared key")));
    }

    // when: the mill is heard started
    hearing(&listener, &[a_start(1, "The Mill")]).await;
    // then: it is known by the name it started with
    assert_eq!(name_of_the_mill(&wired).await.as_deref(), Some("The Mill"));

    // when: a rename and an older one heard late are heard
    hearing(
        &listener,
        &[
            a_renaming(3, "The Old Mill"),
            a_renaming(2, "The Water Mill"),
        ],
    )
    .await;
    // then: it is known by the newest
    assert_eq!(
        name_of_the_mill(&wired).await.as_deref(),
        Some("The Old Mill"),
        "a rename heard late changes nothing"
    );
}

#[tokio::test]
async fn a_project_heard_started_may_be_blocked_and_one_heard_deleted_no_more() {
    // given: the listener remembering projects, and the mill heard started
    let wired = wiring::a_workbench().await;
    let listener = crate::projects_heard::listening(&wired);
    hearing(&listener, &[a_start(1, "The Mill")]).await;
    let the_mill = || BlockedSubject::Project(ProjectLink::from(THE_MILL));

    // expect: ada may keep it out
    wired
        .blocks
        .block(the_mill(), BlockedFrom::Inviting, &ada())
        .await
        .expect("a project heard of is blocked");

    // when: it is heard deleted
    hearing(&listener, &[a_deletion(4, OffsetDateTime::UNIX_EPOCH)]).await;

    // then: it is blocked no more
    assert!(matches!(
        wired
            .blocks
            .block(the_mill(), BlockedFrom::Inviting, &ada())
            .await,
        Err(BlocksError::ProjectNotThere)
    ));
}

#[tokio::test]
async fn a_project_heard_deleted_is_named_no_more_and_its_tombstone_kept_until_forgotten() {
    // given: the listener remembering projects
    let wired = wiring::a_workbench().await;
    let listener = crate::projects_heard::listening(&wired);
    let gone = OffsetDateTime::UNIX_EPOCH + Duration::days(10);

    // when: the mill's start, its deletion and a rename heard late are heard
    hearing(
        &listener,
        &[
            a_start(1, "The Mill"),
            a_deletion(4, gone),
            a_renaming(3, "Late"),
        ],
    )
    .await;

    // then: it is named no more
    assert_eq!(name_of_the_mill(&wired).await, None);
    // and: its tombstone is kept from its deletion until forgotten
    assert_eq!(
        wired
            .blocks
            .forget_tombstones_laid_before(gone, 10)
            .await
            .expect("forgetting should succeed"),
        0,
        "the tombstone was laid when the project was deleted"
    );
    assert_eq!(
        wired
            .blocks
            .forget_tombstones_laid_before(gone + Duration::SECOND, 10)
            .await
            .expect("forgetting should succeed"),
        1
    );
}

#[tokio::test]
async fn tombstones_are_forgotten_no_more_than_asked_the_oldest_first() {
    // given: the loom and the shed known, deleted a day apart
    let wired = wiring::a_workbench().await;
    let listener = crate::projects_heard::listening(&wired);
    let at = |day| OffsetDateTime::UNIX_EPOCH + Duration::days(day);
    for (project, day) in [(wiring::THE_SHED, 2), (wiring::THE_LOOM, 1)] {
        hearing(
            &listener,
            &[eventpublishing::published(
                DELETED,
                "project",
                project,
                5,
                json!({ "version": 0, "name": "DELETED" }),
                &Agent::System,
                at(day),
            )],
        )
        .await;
    }

    // when: one tombstone is forgotten of those laid before the third day
    let forgotten = wired
        .blocks
        .forget_tombstones_laid_before(at(3), 1)
        .await
        .expect("forgetting should succeed");

    // then: one is forgotten, the loom's, laid first
    assert_eq!(forgotten, 1);
    assert_eq!(
        wired
            .blocks
            .forget_tombstones_laid_before(at(3), 10)
            .await
            .expect("forgetting should succeed"),
        1,
        "only the shed's is left"
    );
}

#[tokio::test]
async fn what_tells_no_name_nor_a_deletion_is_refused() {
    // given: the listener remembering projects
    let wired = wiring::a_workbench().await;
    let listener = crate::projects_heard::listening(&wired);

    // expect: what tells no name nor a deletion is refused
    for unreadable in [
        a_message(
            DETAILS_CHANGED,
            2,
            json!({ "version": 0, "name": "DETAILS_CHANGED", "description": "" }),
            OffsetDateTime::UNIX_EPOCH,
        ),
        a_message(
            TRASHED,
            2,
            json!({ "version": 0, "name": "TRASHED", "until": "2023-12-14T22:13:20Z" }),
            OffsetDateTime::UNIX_EPOCH,
        ),
    ] {
        assert!(listener.handle(&unreadable).await.is_err());
    }
}

fn restated(told: Value) -> Message {
    Message::opening(
        RoutingKey::parse(RESTATED).expect("a declared key"),
        told,
        time::OffsetDateTime::UNIX_EPOCH,
    )
}

#[tokio::test]
async fn a_project_told_again_is_known_by_the_name_told_and_no_more_once_told_deleted() {
    // given: the listener remembering projects, which knows an old name of the mill
    let wired = wiring::a_workbench().await;
    let listener = crate::projects_heard::listening(&wired);
    hearing(&listener, &[a_start(1, "The Mill")]).await;

    // when: the mill is told again under the name it went by since
    hearing(
        &listener,
        &[restated(json!({
            "id": THE_MILL,
            "version": 3,
            "standing": "kept",
            "name": "The Old Mill",
            "in_the_trash": false,
        }))],
    )
    .await;

    // then: it is known by that name
    assert_eq!(
        name_of_the_mill(&wired).await.as_deref(),
        Some("The Old Mill")
    );

    // when: it is told again as deleted
    hearing(
        &listener,
        &[restated(
            json!({ "id": THE_MILL, "version": 4, "standing": "deleted" }),
        )],
    )
    .await;

    // then: it is known no more
    assert_eq!(name_of_the_mill(&wired).await, None);
}
