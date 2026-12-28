use std::sync::Arc;

use accounts_contract::{DELETED, SIGNED_UP, SIGNED_UP_BY_INVITATION};
use axum_test::TestServer;
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, Version};
use messaging::Message;
use readings_contract::ListedReadingCopyDTO;
use serde_json::{Value, json};

use crate::wiring;
use crate::wiring::Wired;

const ADA: &str = "account_ada";

fn told(routing: &str, version: u64, event: Value) -> Message {
    eventpublishing::published(
        routing,
        "account",
        ADA,
        version,
        event,
        &Agent::System,
        clock::at(1_700_000_000),
    )
}

fn signed_up(routing: &str, told_as: &str, named: &str) -> Message {
    told(
        routing,
        1,
        json!({
            "version": 1,
            "name": told_as,
            "personal": { "name": named, "email": "ada@example.org" },
        }),
    )
}

fn deleted() -> Message {
    told(DELETED, 9, json!({ "version": 9, "name": "DELETED" }))
}

/// The readings without accounts, where everyone may do everything, with a copy Ada made.
async fn a_copy_by_ada() -> (Wired, TestServer) {
    let wired = wiring::a_workbench(Arc::new(FixedClock::new(clock::at(1_700_000_000)))).await;
    let as_ = |account: &str| wired.served_as(Agent::Account(AccountId::from(account)));
    as_(ADA)
        .post("/readings/copies")
        .json(&json!({
            "project": "project_loom",
            "name": "Ada's copy",
            "shared": { "kind": "book" },
            "open_until": null,
            "deleted_on": null,
        }))
        .await
        .assert_status(axum::http::StatusCode::CREATED);
    wired.settle().await;
    let hedy = as_("account_hedy");

    (wired, hedy)
}

async fn the_copy_listed_for(server: &TestServer) -> ListedReadingCopyDTO {
    let [copy] = server
        .get("/readings/copies?project=project_loom")
        .await
        .json::<Vec<ListedReadingCopyDTO>>()
        .try_into()
        .expect("one copy");

    copy
}

async fn maker_listed_for(hedy: &TestServer) -> Option<String> {
    let [copy] = hedy
        .get("/readings/copies?project=project_loom")
        .await
        .json::<Vec<ListedReadingCopyDTO>>()
        .try_into()
        .expect("one copy");

    copy.maker
}

#[tokio::test]
async fn a_copy_names_whoever_made_it_as_they_signed_up_and_no_one_once_their_account_is_deleted() {
    // given: a copy ada made
    let (wired, hedy) = a_copy_by_ada().await;

    // expect: before her sign-up is heard, the copy names no one
    assert_eq!(maker_listed_for(&hedy).await, None);

    // when: her sign-up is heard
    wired.told(signed_up(SIGNED_UP, "SIGNED_UP", "Ada")).await;

    // then: the copy names her
    assert_eq!(maker_listed_for(&hedy).await.as_deref(), Some("Ada"));

    // when: her account is deleted, and her sign-up is told once more
    wired.told(deleted()).await;
    wired
        .told(signed_up(
            SIGNED_UP_BY_INVITATION,
            "SIGNED_UP_BY_INVITATION",
            "Ada",
        ))
        .await;

    // then: the copy stays, naming no one, as it belongs to the project
    assert_eq!(maker_listed_for(&hedy).await, None);
}

#[tokio::test]
async fn a_copy_whose_maker_is_deleted_stays_and_neither_its_list_nor_its_events_name_them() {
    // given: a copy Ada made, which she may change as its maker
    let (wired, _) = a_copy_by_ada().await;
    let ada = wired.served_as(Agent::Account(AccountId::from(ADA)));
    let copy = the_copy_listed_for(&ada).await;
    assert!(copy.made_by_you);

    // when: her account is deleted
    wired.told(deleted()).await;

    // then: the copy stays, listed as made by someone else
    let listed = the_copy_listed_for(&ada).await;
    assert_eq!(listed.id, copy.id);
    assert!(!listed.made_by_you, "the list no longer names her");
    // and: its events no longer name her either, compacted into one snapshot by the system
    let events = wired
        .events
        .read_from(
            None,
            &AggregateId::from(copy.id.as_str()),
            readings_core::KIND,
            Version::ZERO,
        )
        .await
        .expect("reading should succeed");
    assert_eq!(events.len(), 1);
    assert!(events[0].metadata.is_snapshot);
    assert_eq!(events[0].metadata.agent, Agent::System);
}
