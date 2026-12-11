use axum::http::StatusCode;
use axum_test::TestResponse;
use clock::Clock;
use guests_contract::{
    CameBackDTO, ComeBackRequest, JoinAsGuestRequest, JoinedGuestDTO, SubjectDTO, refused,
};
use guests_core::{GuestId, GuestsError, ONE_TIME_TOKEN_VALID_FOR};
use time::Duration;

use crate::support::{
    Guests, IssuingAnswer, an_invitation, guest_session_set, guests, named, refusal,
};

/// Priya joined the loom through a link; the guest she is.
async fn priya_joined() -> (Guests, GuestId) {
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    let token = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .issued()
        .token
        .expect("a link made has a token");
    guests.settle().await;
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: "Priya".to_owned(),
            email: Some("priya@example.org".to_owned()),
            password: None,
            consents: Vec::new(),
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;
    let priya = guests
        .as_("account_otto")
        .get("/guests?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<JoinedGuestDTO>>()[0]
        .guest
        .parse::<GuestId>()
        .expect("a guest listed has an id");

    (guests, priya)
}

/// A one-time token issued for the guest, as a mail would carry it.
async fn issued_for(guests: &Guests, guest: &GuestId) -> String {
    guests
        .core
        .issue_one_time_token(guest)
        .await
        .expect("issuing should succeed")
        .written()
}

/// Signing in once with the token, signed out.
async fn signing_in_once(guests: &Guests, token: &str) -> TestResponse {
    guests
        .anyone()
        .post("/guests/sessions/once")
        .json(&ComeBackRequest {
            token: token.to_owned(),
        })
        .await
}

#[tokio::test]
async fn a_one_time_token_signs_a_guest_in_as_themselves_once() {
    // given: a one-time token issued for priya
    let (guests, priya) = priya_joined().await;
    let once = issued_for(&guests, &priya).await;

    // when: she signs in with it
    let signed_in = signing_in_once(&guests, &once).await;

    // then: she is welcomed by name, to what she reads, a session begun
    signed_in.assert_status_ok();
    let session = guest_session_set(&signed_in).expect("signing in begins a session");
    assert!(!session.contains(&once));
    assert_eq!(
        signed_in.json::<CameBackDTO>(),
        CameBackDTO {
            name: "Priya".to_owned(),
            subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
        }
    );

    // when: the token is followed again
    let again = signing_in_once(&guests, &once).await;

    // then: it leads nowhere, and begins no session
    again.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(guest_session_set(&again), None);
}

#[tokio::test]
async fn a_one_time_token_run_out_or_made_up_leads_nowhere_while_another_still_signs_in() {
    // given: two one-time tokens issued for priya, the second a day after the first
    let (guests, priya) = priya_joined().await;
    let first = issued_for(&guests, &priya).await;
    let issued_at = guests.clock.now();
    guests.clock.set(issued_at + Duration::days(1));
    let second = issued_for(&guests, &priya).await;

    // when: a week after the first, both are followed, and tokens made up
    guests.clock.set(issued_at + ONE_TIME_TOKEN_VALID_FOR);
    let run_out = signing_in_once(&guests, &first).await;
    let guessed = signing_in_once(&guests, &format!("{priya}.0123456789abcdef")).await;
    let nobody = signing_in_once(&guests, "guest_nobody.0123456789abcdef").await;
    let nonsense = signing_in_once(&guests, "nonsense").await;

    // then: the first has run out, and those made up lead nowhere
    for nowhere in [&run_out, &guessed, &nobody, &nonsense] {
        nowhere.assert_status(StatusCode::NOT_FOUND);
        assert_eq!(guest_session_set(nowhere), None);
    }
    // and: the second still signs her in
    signing_in_once(&guests, &second).await.assert_status_ok();
}

#[tokio::test]
async fn a_guest_shut_out_is_told_so_and_signs_in_with_the_token_once_let_back_in() {
    // given: a one-time token issued for priya, and otto, an author, shut her out
    let (guests, priya) = priya_joined().await;
    let once = issued_for(&guests, &priya).await;
    guests
        .as_("account_otto")
        .put(&format!("/guests/{priya}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // when: she signs in with it
    let shut_out = signing_in_once(&guests, &once).await;

    // then: she is told she was shut out, and no session begins
    assert_eq!(refusal(&shut_out), refused::SHUT_OUT);
    assert_eq!(guest_session_set(&shut_out), None);

    // when: otto lets her back in, and she signs in with it again
    guests
        .as_("account_otto")
        .delete(&format!("/guests/{priya}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;
    let let_in = signing_in_once(&guests, &once).await;

    // then: it signs her in, as it was not used
    let_in.assert_status_ok();
}

#[tokio::test]
async fn a_guest_who_is_not_there_is_issued_no_one_time_token() {
    // given: the guests, priya among them
    let (guests, _) = priya_joined().await;

    // when: a token is issued for a guest that is not there
    let issued = guests
        .core
        .issue_one_time_token(&GuestId::generate(guests.clock.now()))
        .await;

    // then: there is no such guest
    assert!(matches!(issued, Err(GuestsError::GuestNotThere)));
}
