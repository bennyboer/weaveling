use std::sync::Arc;

use clock::FixedClock;
use eventsourcing::{AccountId, Agent};
use members_contract::{ABANDONED, DISBANDED, FOUNDED, JOINED, LEFT, REMOVED, ROLE_CHANGED, role};
use messaging::{Message, RoutingKey};
use projects_contract::{RESTORED, TRASHED};
use readings_core::ReadingsError;
use serde_json::{Value, json};

use crate::wiring;
use crate::wiring::Wired;

const THE_LOOM: &str = "project_loom";

const ROLES: &str = "readings-remember-roles";

const STANDING: &str = "readings-remember-standing";

/// The readings with accounts, where no member has been heard of yet.
async fn heard() -> Wired {
    wiring::a_workbench_with_accounts(Arc::new(FixedClock::new(clock::at(1_700_000_000)))).await
}

fn told(routing: &str, kind: &str, version: u64, event: Value) -> Message {
    eventpublishing::published(
        routing,
        kind,
        THE_LOOM,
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

fn disbanded(version: u64) -> Message {
    told(
        DISBANDED,
        "members",
        version,
        json!({ "version": version, "name": "DISBANDED" }),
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

async fn reads(heard: &Wired, account: &str) -> bool {
    match heard
        .readings
        .live_book(THE_LOOM, &Agent::Account(AccountId::from(account)))
        .await
    {
        Ok(_) => true,
        Err(ReadingsError::ProjectNotThere) => false,
        Err(failed) => panic!("asking should succeed: {failed:?}"),
    }
}

#[tokio::test]
async fn the_listeners_hear_who_is_a_member_in_which_role_and_what_is_in_the_trash() {
    // given: the listeners
    let heard = heard().await;

    // expect: one hears every word on who is a member in which role
    for routing in [FOUNDED, JOINED, ROLE_CHANGED, LEFT, REMOVED, DISBANDED] {
        assert!(
            heard
                .listener(ROLES)
                .hears(&RoutingKey::parse(routing).expect("a declared key")),
            "{routing}"
        );
    }
    // and: not the abandoning that follows the last removal
    assert!(
        !heard
            .listener(ROLES)
            .hears(&RoutingKey::parse(ABANDONED).expect("a declared key"))
    );
    // and: the other a project put in the trash and restored
    for routing in [TRASHED, RESTORED] {
        assert!(
            heard
                .listener(STANDING)
                .hears(&RoutingKey::parse(routing).expect("a declared key")),
            "{routing}"
        );
    }
}

#[tokio::test]
async fn the_book_of_a_project_is_read_by_its_members_alone() {
    // given: Ada founding the loom and Bo joining it, as the members told the readings
    let heard = heard().await;
    heard.told(founded("account_ada")).await;
    heard.told(joined(2, "account_bo")).await;

    // expect: Ada and Bo read its book, and Grace does not
    assert!(reads(&heard, "account_ada").await);
    assert!(reads(&heard, "account_bo").await);
    assert!(!reads(&heard, "account_grace").await);
}

#[tokio::test]
async fn one_who_left_or_whose_project_was_disbanded_reads_no_more() {
    // given: Ada and Bo in the loom
    let heard = heard().await;
    heard.told(founded("account_ada")).await;
    heard.told(joined(2, "account_bo")).await;

    // when: Bo leaves it
    heard.told(left(3, "account_bo")).await;

    // then: he reads no more, and Ada still does
    assert!(!reads(&heard, "account_bo").await);
    assert!(reads(&heard, "account_ada").await);
    // when: the loom is disbanded
    heard.told(disbanded(4)).await;
    // then: Ada reads no more either
    assert!(!reads(&heard, "account_ada").await);
}

#[tokio::test]
async fn a_project_in_the_trash_is_read_by_nobody_until_restored() {
    // given: Ada in the loom
    let heard = heard().await;
    heard.told(founded("account_ada")).await;

    // when: the loom is put in the trash
    heard.told(trashed(4)).await;

    // then: she reads no more
    assert!(!reads(&heard, "account_ada").await);
    // when: it is restored
    heard.told(restored(5)).await;
    // then: she reads again
    assert!(reads(&heard, "account_ada").await);
}

#[tokio::test]
async fn a_joining_heard_after_the_leaving_that_followed_it_changes_nothing() {
    // given: Ada in the loom
    let heard = heard().await;
    heard.told(founded("account_ada")).await;

    // when: Grace's leaving of the loom is heard before her joining
    heard.told(left(4, "account_grace")).await;
    heard.told(joined(3, "account_grace")).await;

    // then: she does not read its book
    assert!(!reads(&heard, "account_grace").await);
}
