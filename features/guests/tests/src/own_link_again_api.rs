use axum::http::StatusCode;
use guests_contract::{
    ComeBackRequest, GuestInvitationDTO, JoinAsGuestRequest, JoinedDTO, SendOwnLinkAgainRequest,
    refused,
};

use crate::support::{Guests, SERVED_AT, an_invitation, guests, named, refusal};

/// Priya, joined the loom through ada's link with her address: the link's token, and her own link's.
async fn priya_joined() -> (Guests, String, String) {
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    let token = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .json::<GuestInvitationDTO>()
        .token
        .expect("a link made has a token");
    guests.settle().await;
    let own = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: token.clone(),
            name: "Priya".to_owned(),
            email: Some("priya@example.org".to_owned()),
            password: None,
        })
        .await
        .json::<JoinedDTO>()
        .personal_link
        .expect("a guest is told their own link");
    guests.settle().await;

    (guests, token, own)
}

async fn sent_again(guests: &Guests, token: &str, email: &str) -> axum_test::TestResponse {
    guests
        .anyone()
        .post("/guests/links/resend")
        .json(&SendOwnLinkAgainRequest {
            token: token.to_owned(),
            email: email.to_owned(),
        })
        .await
}

async fn comes_back(guests: &Guests, own: &str) -> StatusCode {
    guests
        .anyone()
        .post("/guests/sessions")
        .json(&ComeBackRequest {
            token: own.to_owned(),
        })
        .await
        .status_code()
}

#[tokio::test]
async fn a_guest_has_their_own_link_sent_again_and_the_one_before_lets_nobody_in() {
    // given: priya, who joined with her address
    let (guests, token, before) = priya_joined().await;

    // when: she asks for her own link again, on a device she never joined on
    sent_again(&guests, &token, " Priya@Example.org ")
        .await
        .assert_status(StatusCode::ACCEPTED);
    guests.settle().await;

    // then: a new link is mailed to her, saying it is sent again
    let mailed = guests.mailbox.sent_to("priya@example.org");
    assert_eq!(mailed.len(), 2, "her own link when she joined, and again");
    let again = &mailed[1];
    assert!(again.subject.contains("again"));
    let at = again
        .body
        .find(&format!("{SERVED_AT}/guest/"))
        .expect("the mail holds her own link")
        + format!("{SERVED_AT}/guest/").len();
    let renewed = again.body[at..at + 48].to_owned();
    assert_ne!(renewed, before);
    // and: the link before lets her in no more, the new one does
    assert_eq!(comes_back(&guests, &before).await, StatusCode::NOT_FOUND);
    assert_eq!(comes_back(&guests, &renewed).await, StatusCode::OK);
}

#[tokio::test]
async fn an_address_nobody_joined_with_is_told_alike_and_mailed_nothing() {
    // given: priya, who joined with her address
    let (guests, token, _) = priya_joined().await;

    // when: someone asks for an own link to an address nobody joined with
    let asked = sent_again(&guests, &token, "mallory@example.org").await;

    // then: they are told as priya would be, and nothing is mailed
    asked.assert_status(StatusCode::ACCEPTED);
    assert!(guests.mailbox.sent_to("mallory@example.org").is_empty());
    assert_eq!(guests.mailbox.sent_to("priya@example.org").len(), 1);

    // when: an address that is none, and a link never made, are asked with
    let no_address = sent_again(&guests, &token, "priya").await;
    let no_link = sent_again(&guests, "nowhere", "priya@example.org").await;

    // then: the address is refused, and the link leads nowhere
    no_address.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(refusal(&no_address), refused::EMAIL_INVALID);
    no_link.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn asking_for_one_s_own_link_again_too_often_is_held_back() {
    // given: priya, who joined with her address
    let (guests, token, _) = priya_joined().await;

    // when: her own link is asked for again three times, then once more
    for _ in 0..3 {
        sent_again(&guests, &token, "priya@example.org")
            .await
            .assert_status(StatusCode::ACCEPTED);
    }
    let held_back = sent_again(&guests, &token, "priya@example.org").await;

    // then: the fourth waits, told for how long
    held_back.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refusal(&held_back), refused::TRIES_HELD_BACK);
}
