use axum::http::StatusCode;
use eventsourcing::Agent;
use members_contract::{ABANDONED, DISBANDED, FOUNDED, JOINED, LEFT, REMOVED, ROLE_CHANGED, role};
use messaging::{Message, RoutingKey};
use projects_contract::{RESTORED, TRASHED};
use serde_json::{Value, json};

use crate::support;
use crate::wiring;
use crate::wiring::Fed;

const THE_KILN: &str = "project_kiln";

const ROLES: &str = "feedback-remember-roles";

const STANDING: &str = "feedback-remember-standing";

fn told(routing: &str, kind: &str, version: u64, event: Value) -> Message {
    eventpublishing::published(
        routing,
        kind,
        THE_KILN,
        version,
        event,
        &Agent::System,
        clock::at(1_700_000_000),
    )
}

fn founded(owner: &str) -> Message {
    told(
        FOUNDED,
        "members",
        1,
        json!({ "version": 1, "name": "FOUNDED", "owner": owner }),
    )
}

fn joined(version: u64, account: &str) -> Message {
    told(
        JOINED,
        "members",
        version,
        json!({ "version": version, "name": "JOINED", "account": account, "role": role::READER }),
    )
}

fn left(version: u64, account: &str) -> Message {
    told(
        LEFT,
        "members",
        version,
        json!({ "version": version, "name": "LEFT", "account": account }),
    )
}

fn trashed(version: u64) -> Message {
    told(
        TRASHED,
        "project",
        version,
        json!({ "version": version, "name": "TRASHED", "until": "2026-12-13T00:00:00Z" }),
    )
}

fn restored(version: u64) -> Message {
    told(
        RESTORED,
        "project",
        version,
        json!({ "version": version, "name": "RESTORED" }),
    )
}

/// Whether the account finds the kiln's feedback, rather than being told it is not there.
async fn reads(feedback: &Fed, account: &str) -> bool {
    let asked = support::as_(feedback, account)
        .get(&format!("/feedback/on?project={THE_KILN}"))
        .await;
    match asked.status_code() {
        StatusCode::OK => true,
        StatusCode::NOT_FOUND => false,
        answered => panic!("asking should succeed, not answer {answered}"),
    }
}

#[tokio::test]
async fn the_listeners_hear_who_is_a_member_in_which_role_and_what_is_in_the_trash() {
    // given: the feedback as wired
    let feedback = wiring::a_workbench().await;

    // expect: one hears every word on who is a member in which role
    for routing in [FOUNDED, JOINED, ROLE_CHANGED, LEFT, REMOVED, DISBANDED] {
        assert!(
            feedback
                .listener(ROLES)
                .hears(&RoutingKey::parse(routing).expect("a declared key")),
            "{routing}"
        );
    }
    // and: not the abandoning that follows the last removal
    assert!(
        !feedback
            .listener(ROLES)
            .hears(&RoutingKey::parse(ABANDONED).expect("a declared key"))
    );
    // and: the other a project put in the trash and restored
    for routing in [TRASHED, RESTORED] {
        assert!(
            feedback
                .listener(STANDING)
                .hears(&RoutingKey::parse(routing).expect("a declared key")),
            "{routing}"
        );
    }
}

#[tokio::test]
async fn the_feedback_on_a_project_is_read_by_the_members_heard_of_until_they_leave() {
    // given: ada founding the kiln and bo joining it, as the members tell it
    let feedback = wiring::a_workbench().await;
    feedback.told(&founded("account_ada")).await;
    feedback.told(&joined(2, "account_bo")).await;

    // expect: ada and bo read its feedback, and grace does not
    assert!(reads(&feedback, "account_ada").await);
    assert!(reads(&feedback, "account_bo").await);
    assert!(!reads(&feedback, "account_grace").await);

    // when: bo leaves it
    feedback.told(&left(3, "account_bo")).await;

    // then: he reads it no more, and ada still does
    assert!(!reads(&feedback, "account_bo").await);
    assert!(reads(&feedback, "account_ada").await);
}

#[tokio::test]
async fn the_feedback_on_a_project_is_read_by_nobody_while_it_lies_in_the_trash() {
    // given: ada in the kiln
    let feedback = wiring::a_workbench().await;
    feedback.told(&founded("account_ada")).await;

    // when: the kiln is put in the trash, as the projects tell it
    feedback.told(&trashed(4)).await;

    // then: she reads its feedback no more
    assert!(!reads(&feedback, "account_ada").await);
    // when: it is restored
    feedback.told(&restored(5)).await;
    // then: she reads it again
    assert!(reads(&feedback, "account_ada").await);
}
