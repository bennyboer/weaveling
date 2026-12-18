use axum::http::StatusCode;
use axum::http::header::COOKIE;
use guests_contract::{
    ComeBackRequest, ConsentRequest, GUEST_SESSION_COOKIE, JoinAsGuestRequest, JoinedDTO,
    JoinedGuestDTO, RenameGuestRequest, SignedInGuestDTO, SubjectDTO, purpose, refused,
};

use guests_core::SHUT_OUT_SETTLES_AFTER;
use time::Duration;

use crate::support::{
    Guests, IssuingAnswer, NOW, an_invitation, guest_session_set, guests, named, refusal,
};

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
        .issued()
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
            consents: Vec::new(),
            language: None,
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
            left_email: false,
            consents: Vec::new(),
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

    // when: seven days and a moment have passed unused
    guests
        .clock
        .set(clock::at(NOW) + time::Duration::days(7) + time::Duration::seconds(1));

    // then: her session on the phone ran out, and lets her in no more
    let run_out = guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, phone.as_str())
        .await;
    run_out.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(refusal(&run_out), refused::NO_SESSION);
}

#[tokio::test]
async fn a_session_used_runs_out_a_week_after_its_last_use() {
    // given: priya on her phone
    let (guests, phone, _) = priya_on_two_devices().await;
    let current = |at: time::Duration| {
        guests.clock.set(clock::at(NOW) + at);
        guests
            .anyone()
            .get("/guests/sessions/current")
            .add_header(COOKIE, phone.as_str())
    };

    // when: she reads on five days later
    current(time::Duration::days(5)).await.assert_status_ok();

    // then: she is still let in ten days after she began
    current(time::Duration::days(10)).await.assert_status_ok();
    // and: no more a week and a moment after that
    let run_out = current(time::Duration::days(17) + time::Duration::seconds(1)).await;
    run_out.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(refusal(&run_out), refused::NO_SESSION);
}

#[tokio::test]
async fn a_guest_signed_in_asks_for_another_name_and_their_own_link_again() {
    // given: priya on her phone
    let (guests, phone, _) = priya_on_two_devices().await;

    // when: she asks to go by another name, then by a blank one, and for her own link again
    let renamed = guests
        .anyone()
        .put("/guests/current/name")
        .add_header(COOKIE, phone.as_str())
        .json(&RenameGuestRequest {
            name: "Priya R.".to_owned(),
        })
        .await;
    let blank = guests
        .anyone()
        .put("/guests/current/name")
        .add_header(COOKIE, phone.as_str())
        .json(&RenameGuestRequest {
            name: " ".to_owned(),
        })
        .await;
    let sent = guests
        .anyone()
        .post("/guests/current/link")
        .add_header(COOKIE, phone.as_str())
        .await;

    // then: the name is taken, the blank one refused, and the link asked for
    renamed.assert_status(StatusCode::NO_CONTENT);
    blank.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(refusal(&blank), refused::NAME_BLANK);
    sent.assert_status(StatusCode::ACCEPTED);
    // and: she goes by the name taken from now on
    let here = guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, phone.as_str())
        .await
        .json::<SignedInGuestDTO>();
    assert_eq!(here.name, "Priya R.");

    // when: someone without a session asks the same
    let unnamed = guests
        .anyone()
        .put("/guests/current/name")
        .json(&RenameGuestRequest {
            name: "Mallory".to_owned(),
        })
        .await;
    let unsent = guests.anyone().post("/guests/current/link").await;

    // then: neither is let through
    unnamed.assert_status(StatusCode::UNAUTHORIZED);
    unsent.assert_status(StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_guest_consents_to_no_purpose_there_is_not_and_without_a_session_to_none() {
    // given: priya on her phone
    let (guests, phone, _) = priya_on_two_devices().await;

    // when: she consents to something there is not
    let unknown = guests
        .anyone()
        .put("/guests/current/consents/telegrams")
        .add_header(COOKIE, phone.as_str())
        .json(&ConsentRequest { given: true })
        .await;

    // then: it is not found
    unknown.assert_status(StatusCode::NOT_FOUND);

    // when: someone without a session asks the same
    let unsigned = guests
        .anyone()
        .put(&format!(
            "/guests/current/consents/{}",
            purpose::MENTIONS_BY_MAIL
        ))
        .json(&ConsentRequest { given: true })
        .await;

    // then: it is not let through
    unsigned.assert_status(StatusCode::UNAUTHORIZED);
}

/// Priya joined the loom: her own link, and the cookie of the session begun as she joined.
async fn priya_joined() -> (Guests, String, String) {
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
    let joined = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: "Priya".to_owned(),
            email: None,
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await;
    let session = cookie_of(&guest_session_set(&joined).expect("joining begins a session"));
    let own = joined
        .json::<JoinedDTO>()
        .personal_link
        .expect("a guest is told their own link");
    guests.settle().await;

    (guests, own, session)
}

/// Who joined the loom, as otto, an author, finds them.
async fn who_joined(guests: &Guests) -> Vec<JoinedGuestDTO> {
    guests.settle().await;

    guests
        .as_("account_otto")
        .get("/guests?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<JoinedGuestDTO>>()
}

#[tokio::test]
async fn a_guest_shut_out_acts_and_comes_back_no_more_until_let_back_in() {
    // given: priya joined the loom, with a session running
    let (guests, own, session) = priya_joined().await;
    let priya = who_joined(&guests).await[0].guest.clone();
    let here = || {
        guests
            .anyone()
            .get("/guests/sessions/current")
            .add_header(COOKIE, session.as_str())
    };
    here().await.assert_status_ok();

    // when: otto, an author, shuts her out
    guests
        .as_("account_otto")
        .put(&format!("/guests/{priya}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: she is listed shut out since now
    assert_eq!(
        who_joined(&guests).await[0].shut_out_at,
        Some(clock::text::serialize(clock::at(NOW)))
    );
    // and: her session lets her act no more
    here().await.assert_status(StatusCode::UNAUTHORIZED);
    // and: her own link brings her back no more, telling her why
    let came_back = guests
        .anyone()
        .post("/guests/sessions")
        .json(&ComeBackRequest { token: own.clone() })
        .await;
    came_back.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(refusal(&came_back), refused::SHUT_OUT);

    // when: otto lets her back in
    guests
        .as_("account_otto")
        .delete(&format!("/guests/{priya}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: she is let in, her session lets her act again, and her own link brings her back
    assert_eq!(who_joined(&guests).await[0].shut_out_at, None);
    here().await.assert_status_ok();
    guests
        .anyone()
        .post("/guests/sessions")
        .json(&ComeBackRequest { token: own })
        .await
        .assert_status_ok();
}

#[tokio::test]
async fn only_the_owners_and_authors_shut_a_guest_out() {
    // given: priya joined the loom
    let (guests, _, _) = priya_joined().await;
    let priya = who_joined(&guests).await[0].guest.clone();

    // when: bea, a reader, and marta, outside the project, try to shut her out, and one shuts out nobody known
    let by_a_reader = guests
        .as_("account_bea")
        .put(&format!("/guests/{priya}/shut-out"))
        .await;
    let from_outside = guests
        .as_("account_marta")
        .put(&format!("/guests/{priya}/shut-out"))
        .await;
    let nobody = guests
        .as_("account_otto")
        .put("/guests/guest_nobody/shut-out")
        .await;

    // then: the reader is told it is for the authors, and to the rest there is no such guest
    by_a_reader.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(refusal(&by_a_reader), refused::INVITATIONS_FOR_AUTHORS);
    from_outside.assert_status(StatusCode::NOT_FOUND);
    nobody.assert_status(StatusCode::NOT_FOUND);
    // and: she is let in still
    assert_eq!(who_joined(&guests).await[0].shut_out_at, None);
}

#[tokio::test]
async fn a_shut_out_settles_once_it_stood_seven_days_and_once_only() {
    // given: priya joined the loom, and otto shut her out
    let (guests, _, _) = priya_joined().await;
    let priya = who_joined(&guests).await[0].guest.clone();
    let shut_out = || {
        guests
            .as_("account_otto")
            .put(&format!("/guests/{priya}/shut-out"))
    };
    shut_out().await.assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;
    let settled = || async {
        guests
            .core
            .settle_shut_outs(10)
            .await
            .expect("settling should succeed")
    };

    // when: a little less than seven days pass
    guests
        .clock
        .set(clock::at(NOW) + SHUT_OUT_SETTLES_AFTER - Duration::minutes(1));
    // then: nothing settles
    assert_eq!(settled().await, 0);

    // when: seven days have passed
    guests
        .clock
        .set(clock::at(NOW) + SHUT_OUT_SETTLES_AFTER + Duration::minutes(1));
    // then: her shut-out settles, once
    assert_eq!(settled().await, 1);
    guests.settle().await;
    assert_eq!(settled().await, 0);

    // when: she is let back in, then shut out once more
    guests
        .as_("account_otto")
        .delete(&format!("/guests/{priya}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    shut_out().await.assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // then: the new shut-out settles seven days after it, of its own
    assert_eq!(settled().await, 0);
    guests
        .clock
        .set(clock::at(NOW) + SHUT_OUT_SETTLES_AFTER * 2 + Duration::minutes(2));
    assert_eq!(settled().await, 1);
}
