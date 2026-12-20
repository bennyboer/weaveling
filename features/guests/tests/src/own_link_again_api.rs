use axum::http::StatusCode;
use axum::http::header::COOKIE;
use guests_contract::{
    ComeBackRequest, JoinAsGuestRequest, JoinedDTO, JoinedGuestDTO, MailedResponse,
    SendOwnLinkAgainRequest, refused,
};

use crate::support::{
    Guests, IssuingAnswer, SERVED_AT, an_invitation, guest_session_set, guests, named, refusal,
};

/// Priya, joined the loom through ada's link with her address: the link's token, her own link's,
/// and the cookie of the session begun on the device she joined on.
async fn priya_joined() -> (Guests, String, String, String) {
    priya_joined_in(None).await
}

/// Priya, joined as `priya_joined` tells, on a page speaking a language.
async fn priya_joined_in(language: Option<&str>) -> (Guests, String, String, String) {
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
            token: token.clone(),
            name: "Priya".to_owned(),
            email: Some("priya@example.org".to_owned()),
            password: None,
            consents: Vec::new(),
            language: language.map(str::to_owned),
        })
        .await;
    let session = guest_session_set(&joined)
        .expect("joining begins a session")
        .split(';')
        .next()
        .expect("a cookie set has a name and a value")
        .to_owned();
    let own = joined
        .json::<JoinedDTO>()
        .personal_link
        .expect("a guest is told their own link");
    guests.settle().await;

    (guests, token, own, session)
}

/// The own link in the last mail sent to priya.
fn last_own_link_mailed(guests: &Guests) -> String {
    let mailed = guests.mailbox.sent_to("priya@example.org");
    let last = mailed.last().expect("priya was mailed");
    let at = last
        .body
        .find(&format!("{SERVED_AT}/guest#"))
        .expect("the mail holds her own link")
        + format!("{SERVED_AT}/guest#").len();

    last.body[at..at + 48].to_owned()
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

/// The cookie of the session begun as priya came back through her own link, on another device.
async fn came_back_on_another_device(guests: &Guests, own: &str) -> String {
    let came_back = guests
        .anyone()
        .post("/guests/sessions")
        .json(&ComeBackRequest {
            token: own.to_owned(),
        })
        .await;

    guest_session_set(&came_back)
        .expect("coming back begins a session")
        .split(';')
        .next()
        .expect("a cookie set has a name and a value")
        .to_owned()
}

/// Whether the session the cookie holds still lets priya act.
async fn signed_in(guests: &Guests, session: &str) -> bool {
    guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, session)
        .await
        .status_code()
        == StatusCode::OK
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
    // given: priya, who joined with her address, still signed in where she joined
    let (guests, token, before, joined_on) = priya_joined().await;

    // when: she asks for her own link again, on a device she never joined on
    sent_again(&guests, &token, " Priya@Example.org ")
        .await
        .assert_status(StatusCode::ACCEPTED);
    guests.settle().await;

    // then: a new link is mailed to her, saying it is sent again
    let mailed = guests.mailbox.sent_to("priya@example.org");
    assert_eq!(mailed.len(), 2, "her own link when she joined, and again");
    assert!(mailed[1].subject.contains("again"));
    let renewed = last_own_link_mailed(&guests);
    assert_ne!(renewed, before);
    // and: she is signed out where she joined, as the link before may have been passed on
    assert!(!signed_in(&guests, &joined_on).await);
    // and: the link before lets her in no more, the new one does
    assert_eq!(comes_back(&guests, &before).await, StatusCode::NOT_FOUND);
    assert_eq!(comes_back(&guests, &renewed).await, StatusCode::OK);
}

#[tokio::test]
async fn the_own_link_of_a_guest_goes_out_in_the_language_she_joined_in_each_time() {
    // given: priya joined on a page speaking German
    let (guests, token, _, _) = priya_joined_in(Some("de")).await;

    // when: she asks for her own link again
    sent_again(&guests, &token, "priya@example.org")
        .await
        .assert_status(StatusCode::ACCEPTED);

    // then: both her mails are in German
    let subjects: Vec<String> = guests
        .mailbox
        .sent_to("priya@example.org")
        .into_iter()
        .map(|mail| mail.subject)
        .collect();
    assert_eq!(
        subjects,
        [
            "Dein eigener Link bei Weaveling",
            "Dein eigener Link bei Weaveling, noch einmal"
        ]
    );
}

#[tokio::test]
async fn an_address_nobody_joined_with_is_told_alike_and_mailed_nothing() {
    // given: priya, who joined with her address
    let (guests, token, _, _) = priya_joined().await;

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
async fn asking_for_ones_own_link_again_too_often_is_held_back() {
    // given: priya, who joined with her address
    let (guests, token, _, _) = priya_joined().await;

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

#[tokio::test]
async fn a_guest_has_their_own_link_sent_again_from_their_menu_and_the_one_before_lets_nobody_in() {
    // given: priya, signed in on the device she joined on, and on another she came back on
    let (guests, _, before, session) = priya_joined().await;
    let elsewhere = came_back_on_another_device(&guests, &before).await;

    // when: she has her own link sent again from her menu
    guests
        .anyone()
        .post("/guests/current/link")
        .add_header(COOKIE, session.as_str())
        .await
        .assert_status(StatusCode::ACCEPTED);
    guests.settle().await;

    // then: a new link is mailed to her, saying it is sent again
    let mailed = guests.mailbox.sent_to("priya@example.org");
    assert_eq!(mailed.len(), 2, "her own link when she joined, and again");
    assert!(mailed[1].subject.contains("again"));
    let renewed = last_own_link_mailed(&guests);
    assert_ne!(renewed, before);
    // and: she stays signed in where she asked, and is signed out on the other device
    assert!(signed_in(&guests, &session).await);
    assert!(!signed_in(&guests, &elsewhere).await);
    // and: the link before lets her in no more, the new one does
    assert_eq!(comes_back(&guests, &before).await, StatusCode::NOT_FOUND);
    assert_eq!(comes_back(&guests, &renewed).await, StatusCode::OK);
}

/// Who priya is, as ada finds her among who joined the loom.
async fn priya_listed(guests: &Guests) -> String {
    guests
        .as_("account_ada")
        .get("/guests?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<JoinedGuestDTO>>()
        .into_iter()
        .find(|joined| joined.name.as_deref() == Some("Priya"))
        .expect("priya is listed")
        .guest
}

async fn sent_her_link_again(guests: &Guests, by: &str, guest: &str) -> axum_test::TestResponse {
    guests.as_(by).post(&format!("/guests/{guest}/link")).await
}

#[tokio::test]
async fn an_owner_sends_a_guest_a_new_link_and_the_one_before_lets_nobody_in() {
    // given: priya, who joined with her address, still signed in where she joined
    let (guests, _, before, joined_on) = priya_joined().await;
    let priya = priya_listed(&guests).await;

    // when: ada, an owner, sends her link again
    let sent = sent_her_link_again(&guests, "account_ada", &priya).await;
    guests.settle().await;

    // then: ada is told it went out, and a new link is mailed to priya
    sent.assert_status_ok();
    assert_eq!(
        sent.json::<MailedResponse>(),
        MailedResponse { mailed: true }
    );
    assert_eq!(guests.mailbox.sent_to("priya@example.org").len(), 2);
    let renewed = last_own_link_mailed(&guests);
    assert_ne!(renewed, before);
    // and: she is signed out, and only the new link lets her in
    assert!(!signed_in(&guests, &joined_on).await);
    assert_eq!(comes_back(&guests, &before).await, StatusCode::NOT_FOUND);
    assert_eq!(comes_back(&guests, &renewed).await, StatusCode::OK);
}

#[tokio::test]
async fn only_owners_and_authors_send_a_guest_a_new_link_and_only_to_one_who_left_an_address() {
    // given: priya, who joined with her address, and jonas, who left none
    let (guests, token, _, _) = priya_joined().await;
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: "Jonas".to_owned(),
            email: None,
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;
    let priya = priya_listed(&guests).await;
    let jonas = guests
        .as_("account_ada")
        .get("/guests?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<JoinedGuestDTO>>()
        .into_iter()
        .find(|joined| joined.name.as_deref() == Some("Jonas"))
        .expect("jonas is listed")
        .guest;

    // when: bea, a reader, asks to send priya's link again, and otto, an author, sends jonas's
    let by_reader = sent_her_link_again(&guests, "account_bea", &priya).await;
    let to_jonas = sent_her_link_again(&guests, "account_otto", &jonas).await;

    // then: the reader is refused, and nothing goes to jonas, who left no address
    by_reader.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        to_jonas.json::<MailedResponse>(),
        MailedResponse { mailed: false }
    );
    assert_eq!(guests.mailbox.sent_to("priya@example.org").len(), 1);

    // when: priya is shut out, and her link is asked for again
    guests
        .as_("account_ada")
        .put(&format!("/guests/{priya}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    let shut_out = sent_her_link_again(&guests, "account_ada", &priya).await;

    // then: nothing goes to her either
    assert_eq!(
        shut_out.json::<MailedResponse>(),
        MailedResponse { mailed: false }
    );
    assert_eq!(guests.mailbox.sent_to("priya@example.org").len(), 1);
}

#[tokio::test]
async fn sending_a_guest_a_new_link_counts_with_her_own_asks_and_is_held_back_alike() {
    // given: priya, who asked for her own link again twice
    let (guests, token, _, _) = priya_joined().await;
    let priya = priya_listed(&guests).await;
    for _ in 0..2 {
        sent_again(&guests, &token, "priya@example.org")
            .await
            .assert_status(StatusCode::ACCEPTED);
    }

    // when: ada sends it again, then once more
    let third = sent_her_link_again(&guests, "account_ada", &priya).await;
    let held_back = sent_her_link_again(&guests, "account_ada", &priya).await;

    // then: the third goes out, and the fourth waits
    third.assert_status_ok();
    held_back.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refusal(&held_back), refused::TRIES_HELD_BACK);
}
