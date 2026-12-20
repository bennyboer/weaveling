use axum::http::StatusCode;
use axum_test::TestResponse;
use eventsourcing::Agent;
use guests_contract::{
    ForWhomDTO, GuestInvitationDTO, IssuedInvitationResponse, MakeGuestInvitationsRequest,
};
use messaging::Message;
use readings_contract::MADE;
use serde_json::json;
use time::Duration;

use crate::support::{Guests, NOW, guests, on};

/// The readings telling that a copy of the loom project was made, open with no end.
fn made(copy: &str) -> Message {
    eventpublishing::published_in_context(
        MADE,
        "reading-copy",
        copy,
        1,
        json!({
            "version": 1,
            "name": "MADE",
            "copy_name": "For the group",
            "extent": { "kind": "book" },
            "open_until": null,
            "deleted_on": null,
        }),
        json!({ "project": "project_loom" }),
        &Agent::System,
        clock::at(NOW),
    )
}

/// An account inviting people to a copy by their addresses.
async fn invites(guests: &Guests, account: &str, copy: &str, emails: &[&str]) -> TestResponse {
    guests
        .as_(account)
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on(copy),
            password: None,
            for_whom: ForWhomDTO::People {
                emails: emails.iter().map(|email| (*email).to_owned()).collect(),
                language: None,
                known: Vec::new(),
            },
        })
        .await
}

/// Whom the invitations to a copy are meant for, as ada finds them listed.
async fn invited_on(guests: &Guests, copy: &str) -> Vec<String> {
    guests.settle().await;

    guests
        .as_("account_ada")
        .get(&format!("/guests/invitations?subject=reading_copy:{copy}"))
        .await
        .json::<Vec<GuestInvitationDTO>>()
        .iter()
        .map(|invitation| invitation.meant.named().to_owned())
        .collect()
}

#[tokio::test]
async fn people_invited_to_a_copy_not_heard_of_yet_are_invited_once_it_is_heard_made() {
    // given: the guests feature, not having heard of a copy ada just made
    let guests = guests().await;

    // when: ada invites lena and jonas to it at once
    let asked = invites(
        &guests,
        "account_ada",
        "copy_new",
        &["lena@example.org", "jonas@example.org"],
    )
    .await;

    // then: it is taken, to be sent once the copy is heard of, and nothing is issued yet
    asked.assert_status(StatusCode::ACCEPTED);
    assert!(asked.json::<Vec<IssuedInvitationResponse>>().is_empty());
    // when: the copy is heard made
    guests.told(made("copy_new")).await;
    // then: each has a link of their own to it
    let mut invited = invited_on(&guests, "copy_new").await;
    invited.sort();
    assert_eq!(
        invited,
        ["jonas@example.org", "lena@example.org"],
        "the copy is made before its people are invited, but guests may hear of it only after"
    );
}

#[tokio::test]
async fn invitations_waiting_for_a_copy_go_out_once_and_only_as_whoever_asked_may_still_invite() {
    // given: the guests feature, not having heard of a copy
    let guests = guests().await;

    // when: ada, an owner, and bea, a reader, each invite someone to it
    invites(&guests, "account_ada", "copy_new", &["lena@example.org"])
        .await
        .assert_status(StatusCode::ACCEPTED);
    invites(&guests, "account_bea", "copy_new", &["mallory@example.org"])
        .await
        .assert_status(StatusCode::ACCEPTED);
    // and: the copy is heard made in the loom project, twice over
    guests.told(made("copy_new")).await;
    guests.told(made("copy_new")).await;

    // then: only ada's invitation goes out, and once
    assert_eq!(
        invited_on(&guests, "copy_new").await,
        ["lena@example.org"],
        "a reader of the project invites nobody, whether the copy was heard of before or after"
    );
}

#[tokio::test]
async fn invitations_waiting_for_a_copy_that_never_comes_are_dropped_after_an_hour() {
    // given: ada having invited lena to a copy not heard of
    let guests = guests().await;
    invites(&guests, "account_ada", "copy_late", &["lena@example.org"])
        .await
        .assert_status(StatusCode::ACCEPTED);

    // when: an hour and more passes, and the pending invitations are swept
    guests
        .clock
        .set(clock::at(NOW) + guests_core::PENDING_KEPT_FOR + Duration::minutes(1));
    let dropped = guests
        .core
        .drop_pending_invitations(100)
        .await
        .expect("dropping should succeed");

    // then: hers is dropped
    assert_eq!(dropped, 1);
    // and: the copy heard of after that invites nobody
    guests.told(made("copy_late")).await;
    assert!(invited_on(&guests, "copy_late").await.is_empty());
}
