use accounts_support::HearsAccountNames;
use axum::http::StatusCode;
use eventsourcing::AccountId;
use guests_contract::{GuestInvitationDTO, InvitedToDTO, MakeGuestInvitationsRequest};

use crate::support::{
    Guests, INVITED_TO, IssuingAnswer, NOW, an_invitation, extended, following_link, guests, named,
    signed_up,
};

/// The guests feature having heard ada's name and the loom's, and the token of a link ada made to the loom.
async fn a_link_shared_by_ada(asked: MakeGuestInvitationsRequest) -> (Guests, String) {
    let guests = guests().await;
    signed_up(&guests.core, "account_ada", "Ada Lovelace").await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    let token = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&asked)
        .await
        .issued()
        .token
        .expect("a link made has a token");
    guests.settle().await;

    (guests, token)
}

#[tokio::test]
async fn a_link_followed_tells_anyone_who_shares_what_and_whether_it_asks_a_password() {
    // given: a link ada made to the loom, asking a password
    let (guests, token) = a_link_shared_by_ada(MakeGuestInvitationsRequest {
        password: Some("weft".to_owned()),
        ..an_invitation("copy_loom", "Writing group")
    })
    .await;

    // when: someone signed out follows it
    let invited = guests
        .anyone()
        .post(INVITED_TO)
        .json(&following_link(&token))
        .await;

    // then: they are told ada shares the loom, open without end, asking a password
    invited.assert_status_ok();
    assert_eq!(
        invited.json::<InvitedToDTO>(),
        InvitedToDTO::Open {
            shared_by: Some("Ada Lovelace".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            open_until: None,
            asks_password: true,
            email: None,
            for_account: false,
        }
    );
}

#[tokio::test]
async fn a_link_whose_sharer_is_gone_tells_nobody_as_who_shares_it() {
    // given: a link ada made, and her account deleted since
    let (guests, token) = a_link_shared_by_ada(an_invitation("copy_loom", "For Lena")).await;
    guests
        .core
        .forget_account_name(None, &AccountId::from("account_ada"), clock::at(NOW))
        .await
        .expect("hearing an account deleted should succeed");

    // when: it is followed
    let invited = guests
        .anyone()
        .post(INVITED_TO)
        .json(&following_link(&token))
        .await;

    // then: it still leads to the loom, shared by nobody named
    assert!(matches!(
        invited.json::<InvitedToDTO>(),
        InvitedToDTO::Open { shared_by: None, subject_name, .. } if subject_name == "Chapters 1–3"
    ));
}

#[tokio::test]
async fn a_link_to_a_copy_closed_since_says_only_that() {
    // given: a link to the loom, which closed an hour ago
    let (guests, token) = a_link_shared_by_ada(an_invitation("copy_loom", "For Lena")).await;
    extended(&guests.core, "copy_loom", clock::at(NOW - 60 * 60), 3).await;

    // when: it is followed
    let invited = guests
        .anyone()
        .post(INVITED_TO)
        .json(&following_link(&token))
        .await;

    // then: it tells it is closed, and neither who shares it nor what
    assert_eq!(invited.json::<InvitedToDTO>(), InvitedToDTO::Closed);
    assert!(!invited.text().contains("Ada"));
}

#[tokio::test]
async fn a_link_withdrawn_or_never_made_leads_nowhere() {
    // given: a link ada made, then withdrew
    let (guests, token) = a_link_shared_by_ada(an_invitation("copy_loom", "For Lena")).await;
    let ada = guests.as_("account_ada");
    let made = ada
        .get("/guests/invitations?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<GuestInvitationDTO>>();
    ada.post(&format!("/guests/invitations/{}/withdrawn", made[0].id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // when: it is followed, and so is a link never made
    let withdrawn = guests
        .anyone()
        .post(INVITED_TO)
        .json(&following_link(&token))
        .await;
    let never_made = guests
        .anyone()
        .post(INVITED_TO)
        .json(&following_link("nowhere"))
        .await;

    // then: both lead nowhere
    withdrawn.assert_status(StatusCode::NOT_FOUND);
    never_made.assert_status(StatusCode::NOT_FOUND);
}
