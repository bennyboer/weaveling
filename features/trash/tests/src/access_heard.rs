use access::InMemoryAccess;
use axum::http::StatusCode;
use axum_test::TestServer;
use eventsourcing::{AccountId, Agent};
use members_contract::{FOUNDED, JOINED, role};
use messaging::Message;
use projects_contract::{RESTORED, TRASHED};
use serde_json::{Value, json};

use crate::wiring::{PROJECT, Wired};

const ROLES: &str = "trash-remember-roles";
const STANDING: &str = "trash-remember-standing";

fn told(routing: &str, aggregate: &str, version: u64, event: Value) -> Message {
    eventpublishing::published(
        routing,
        aggregate,
        PROJECT,
        version,
        event,
        &Agent::System,
        clock::at(1_700_000_000),
    )
}

async fn hears(wired: &Wired, listener: &str, message: Message) {
    wired
        .listener(listener)
        .handle(&message)
        .await
        .expect("a word on who may do what is taken in");
}

fn as_account(wired: &Wired, account: &str) -> TestServer {
    TestServer::new(
        wired
            .routes
            .clone()
            .served_as(Agent::Account(AccountId::from(account))),
    )
}

async fn status_for(wired: &Wired, account: &str) -> StatusCode {
    as_account(wired, account)
        .get(&format!("/trash?project={PROJECT}"))
        .await
        .status_code()
}

/// Ada founds the project and Grace joins it as a reader.
async fn the_members_heard(wired: &Wired) {
    hears(
        wired,
        ROLES,
        told(
            FOUNDED,
            "members",
            1,
            json!({ "version": 1, "name": "FOUNDED", "owner": "account_ada" }),
        ),
    )
    .await;
    hears(
        wired,
        ROLES,
        told(
            JOINED,
            "members",
            2,
            json!({ "version": 2, "name": "JOINED", "account": "account_grace", "role": role::READER }),
        ),
    )
    .await;
}

#[tokio::test]
async fn the_owner_heard_may_read_the_trash_a_reader_is_refused_and_nobody_else_finds_it() {
    // given: the trash before it heard of any member
    let wired = crate::wiring::a_workbench(InMemoryAccess::new()).await;
    // and: nobody may read it yet
    assert_eq!(
        status_for(&wired, "account_ada").await,
        StatusCode::NOT_FOUND
    );

    // when: the members are heard
    the_members_heard(&wired).await;

    // then: Ada, the owner, may read the trash
    assert_eq!(status_for(&wired, "account_ada").await, StatusCode::OK);
    // and: Grace, a reader, is refused it
    assert_eq!(
        status_for(&wired, "account_grace").await,
        StatusCode::FORBIDDEN
    );
    // and: Bo, who is not a member, may not
    assert_eq!(
        status_for(&wired, "account_bo").await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_project_in_the_trash_shows_its_trash_to_nobody_until_restored() {
    // given: the members heard
    let wired = crate::wiring::a_workbench(InMemoryAccess::new()).await;
    the_members_heard(&wired).await;

    // when: the project is put in the trash
    hears(
        &wired,
        STANDING,
        told(
            TRASHED,
            "project",
            4,
            json!({ "version": 4, "name": "TRASHED", "until": "2026-12-13T00:00:00Z" }),
        ),
    )
    .await;

    // then: not even Ada may read its trash
    assert_eq!(
        status_for(&wired, "account_ada").await,
        StatusCode::NOT_FOUND
    );

    // when: it is restored
    hears(
        &wired,
        STANDING,
        told(
            RESTORED,
            "project",
            5,
            json!({ "version": 5, "name": "RESTORED" }),
        ),
    )
    .await;

    // then: Ada may read its trash again
    assert_eq!(status_for(&wired, "account_ada").await, StatusCode::OK);
}
