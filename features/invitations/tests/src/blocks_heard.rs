use blocks_contract::{BLOCKED, FORGOTTEN, LIFTED};
use eventsourcing::{AccountId, Agent};
use invitations_core::{Block, BlockedBy, BlockedFrom, BlockedSubject, KeptBlocks, ProjectLink};
use invitations_messaging::RememberBlocksListener;
use messaging::{Listener, Message};
use serde_json::{Value, json};

use crate::wiring;
use crate::wiring::Wired;

fn told(routing: &str, version: u64, event: Value) -> Message {
    eventpublishing::published(
        routing,
        "block",
        "block_1",
        version,
        event,
        &Agent::Account(AccountId::from("account_ada")),
        clock::at(1_700_000_000),
    )
}

fn the_loom_blocked_by(by: Value, version: u64) -> Message {
    crate::blocks_heard::told(
        BLOCKED,
        version,
        json!({
            "version": 1,
            "name": "BLOCKED",
            "by": by,
            "subject": { "kind": "project", "id": "project_loom" },
            "from": "inviting",
        }),
    )
}

fn by_ada() -> Value {
    json!({ "kind": "account", "id": "account_ada" })
}

fn adas_block() -> Block {
    Block {
        by: BlockedBy::Account(AccountId::from("account_ada")),
        subject: BlockedSubject::Project(ProjectLink::from("project_loom")),
        from: BlockedFrom::Inviting,
    }
}

async fn heard(wired: &Wired, message: &Message) {
    wiring::inboxed(RememberBlocksListener::new(wired.invitations.clone()))
        .handle(message)
        .await
        .expect("the block is taken in");
}

async fn is_blocked(wired: &Wired) -> bool {
    wired
        .blocks
        .is_blocked(&crate::blocks_heard::adas_block())
        .await
        .expect("asking should succeed")
}

#[tokio::test]
async fn a_block_heard_is_kept_and_a_lift_heard_after_it_lets_the_project_in_again() {
    // given: ada's block of the loom heard
    let wired = wiring::a_workbench();
    heard(&wired, &the_loom_blocked_by(by_ada(), 1)).await;

    // then: it is active
    assert!(is_blocked(&wired).await);

    // when: its lift is heard
    heard(
        &wired,
        &told(LIFTED, 2, json!({ "version": 1, "name": "LIFTED" })),
    )
    .await;

    // then: it is not
    assert!(!is_blocked(&wired).await);
}

#[tokio::test]
async fn a_block_forgotten_is_not_kept_again_when_heard_of_late() {
    // given: ada's block heard, then forgotten
    let wired = wiring::a_workbench();
    heard(&wired, &the_loom_blocked_by(by_ada(), 1)).await;
    heard(
        &wired,
        &told(FORGOTTEN, 3, json!({ "version": 1, "name": "FORGOTTEN" })),
    )
    .await;

    // when: the block is heard again, made anew
    heard(&wired, &the_loom_blocked_by(by_ada(), 2)).await;

    // then: it is not active
    assert!(!is_blocked(&wired).await);
}

#[tokio::test]
async fn a_block_by_an_address_is_taken_in_and_left_out() {
    // given: a block of the loom heard, by an address's digest named like ada's account
    let wired = wiring::a_workbench();
    heard(
        &wired,
        &the_loom_blocked_by(json!({ "kind": "address", "id": "account_ada" }), 1),
    )
    .await;

    // then: no account's block is kept
    assert!(!is_blocked(&wired).await);
}
