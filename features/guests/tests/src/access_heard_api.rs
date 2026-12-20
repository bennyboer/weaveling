use axum::http::StatusCode;
use members_contract::{ABANDONED, DISBANDED, FOUNDED, JOINED, LEFT, REMOVED, ROLE_CHANGED};
use messaging::RoutingKey;
use projects_contract::{RESTORED, TRASHED};
use serde_json::json;

use crate::support::{an_invitation, guests, told_of};

const ROLES: &str = "guests-remember-roles";

const STANDING: &str = "guests-remember-standing";

#[tokio::test]
async fn the_listeners_hear_who_is_a_member_in_which_role_and_what_is_in_the_trash() {
    // given: the guests feature as wired
    let guests = guests().await;

    // expect: one hears every word on who is a member in which role
    for routing in [FOUNDED, JOINED, ROLE_CHANGED, LEFT, REMOVED, DISBANDED] {
        assert!(
            guests
                .listener(ROLES)
                .hears(&RoutingKey::parse(routing).expect("a declared key")),
            "{routing}"
        );
    }
    // and: not the abandoning that follows the last removal
    assert!(
        !guests
            .listener(ROLES)
            .hears(&RoutingKey::parse(ABANDONED).expect("a declared key"))
    );
    // and: the other a project put in the trash and restored
    for routing in [TRASHED, RESTORED] {
        assert!(
            guests
                .listener(STANDING)
                .hears(&RoutingKey::parse(routing).expect("a declared key")),
            "{routing}"
        );
    }
}

#[tokio::test]
async fn no_link_is_issued_while_the_project_is_in_the_trash_and_one_is_again_once_restored() {
    // given: the loom project, which ada owns
    let guests = guests().await;

    // when: it is put in the trash
    guests
        .told(told_of(
            TRASHED,
            "project",
            "project_loom",
            4,
            json!({ "version": 4, "name": "TRASHED", "until": "2026-12-13T00:00:00Z" }),
        ))
        .await;

    // then: ada issues no link to its copy, which is not there for her
    guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .assert_status(StatusCode::NOT_FOUND);

    // when: it is restored
    guests
        .told(told_of(
            RESTORED,
            "project",
            "project_loom",
            5,
            json!({ "version": 5, "name": "RESTORED" }),
        ))
        .await;

    // then: she issues one again
    guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .assert_status(StatusCode::CREATED);
}
