use axum::http::StatusCode;
use axum::http::header::COOKIE;
use guests_contract::{
    ComeBackRequest, GUEST_SESSION_COOKIE, GuestInvitationDTO, JoinAsGuestRequest, JoinedDTO,
    SignedInGuestDTO, SubjectDTO, refused,
};

use crate::support::{Guests, NOW, an_invitation, guest_session_set, guests, named, refusal};

/// The cookie a browser sends back for the session a response began.
fn cookie_of(set: &str) -> String {
    set.split(';')
        .next()
        .expect("a cookie set has a name and a value")
        .to_owned()
}

/// Priya joined the loom on her phone, and came back on her laptop: her own link,
/// and the cookies of the session begun on each device.
async fn priya_on_two_devices() -> (Guests, String, String) {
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
    let joined = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: "Priya".to_owned(),
            email: None,
            password: None,
        })
        .await;
    let phone = cookie_of(&guest_session_set(&joined).expect("joining begins a session"));
    let own = joined
        .json::<JoinedDTO>()
        .personal_link
        .expect("a guest is told their own link");
    guests.settle().await;
    let came_back = guests
        .anyone()
        .post("/guests/sessions")
        .json(&ComeBackRequest { token: own })
        .await;
    let laptop = cookie_of(&guest_session_set(&came_back).expect("coming back begins a session"));

    (guests, phone, laptop)
}

#[tokio::test]
async fn a_guest_is_here_through_their_session_and_leaves_on_one_device_alone() {
    // given: priya on her phone and on her laptop
    let (guests, phone, laptop) = priya_on_two_devices().await;

    // when: her phone asks who is here
    let signed_in = guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, phone.as_str())
        .await;

    // then: it is priya, reading the loom
    signed_in.assert_status_ok();
    assert_eq!(
        signed_in.json::<SignedInGuestDTO>(),
        SignedInGuestDTO {
            name: "Priya".to_owned(),
            subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
        }
    );

    // when: she leaves on her phone
    let left = guests
        .anyone()
        .delete("/guests/sessions/current")
        .add_header(COOKIE, phone.as_str())
        .await;

    // then: its cookie is let go of, and her phone gets in no more
    left.assert_status(StatusCode::NO_CONTENT);
    assert!(
        guest_session_set(&left)
            .expect("leaving lets go of the cookie")
            .contains("Max-Age=0")
    );
    let phone_again = guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, phone.as_str())
        .await;
    phone_again.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(refusal(&phone_again), refused::NO_SESSION);
    // and: her laptop still does
    guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, laptop.as_str())
        .await
        .assert_status_ok();
}

#[tokio::test]
async fn no_session_a_session_never_begun_or_one_run_out_lets_nobody_in() {
    // given: priya on her phone
    let (guests, phone, _) = priya_on_two_devices().await;
    let never_begun = format!("{GUEST_SESSION_COOKIE}=nobody's");

    // when: someone asks with no session, or one never begun
    let without = guests.anyone().get("/guests/sessions/current").await;
    let unknown = guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, never_begun.as_str())
        .await;

    // then: nobody is let in
    for refused_one in [&without, &unknown] {
        refused_one.assert_status(StatusCode::UNAUTHORIZED);
        assert_eq!(refusal(refused_one), refused::NO_SESSION);
    }

    // when: thirty days and a moment have passed
    guests
        .clock
        .set(clock::at(NOW) + time::Duration::days(30) + time::Duration::seconds(1));

    // then: her session on the phone ran out, and lets her in no more
    let run_out = guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, phone.as_str())
        .await;
    run_out.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(refusal(&run_out), refused::NO_SESSION);
}
