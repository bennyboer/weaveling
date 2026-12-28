use axum::http::StatusCode;
use axum::http::header::COOKIE;
use clock::Clock;
use guests_contract::{
    GuestInvitationDTO, JoinAsAccountRequest, JoinAsGuestRequest, JoinedGuestDTO,
};
use serde_json::json;
use time::{Duration, OffsetDateTime};

use crate::support::{
    Guests, IssuingAnswer, an_invitation, guest_session_set, guests, signed_up, told_of,
};

/// A link ada made to the copy, for anyone.
async fn a_link_to(guests: &Guests, copy: &str) -> GuestInvitationDTO {
    let issued = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation(copy, "Writing group"))
        .await
        .issued();
    guests.settle().await;

    issued
}

/// Someone joining through the link under a name; the cookie of their session.
async fn joins(guests: &Guests, link: &GuestInvitationDTO, name: &str) -> String {
    let joined = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: link.token.clone().expect("a link made has a token"),
            name: name.to_owned(),
            email: None,
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await;
    joined.assert_status(StatusCode::CREATED);
    guests.settle().await;

    guest_session_set(&joined)
        .expect("joining begins a session")
        .split(';')
        .next()
        .expect("a cookie set has a name and a value")
        .to_owned()
}

/// An account joining through the link as itself.
async fn joins_as(guests: &Guests, account: &str, link: &GuestInvitationDTO) {
    guests
        .as_(account)
        .post("/guests/join/as-account")
        .json(&JoinAsAccountRequest {
            token: link.token.clone().expect("a link made has a token"),
            password: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;
}

/// The guest signed in through the session asks who they are, as any request of theirs does.
async fn asks_as_guest(guests: &Guests, session: &str) {
    guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, session)
        .await
        .assert_status(StatusCode::OK);
}

/// The names of whoever joined the loom, accounts by theirs, as ada finds them.
async fn who_joined_the_loom(guests: &Guests) -> Vec<Option<String>> {
    guests.settle().await;

    guests
        .as_("account_ada")
        .get("/guests?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<JoinedGuestDTO>>()
        .into_iter()
        .map(|joined| joined.name)
        .collect()
}

/// Whether the links ada made to the loom still work, in the order they are listed.
async fn links_working(guests: &Guests) -> Vec<bool> {
    guests.settle().await;

    guests
        .as_("account_ada")
        .get("/guests/invitations?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<GuestInvitationDTO>>()
        .into_iter()
        .map(|link| link.withdrawn_at.is_none())
        .collect()
}

/// The chore forgetting inactive guests and withdrawing unused links, run at a time;
/// how many guests it forgot and how many links it withdrew.
async fn chore_runs_at(guests: &Guests, at: OffsetDateTime) -> (usize, usize) {
    guests.clock.set(at);
    let forgotten = guests
        .core
        .forget_inactive_guests(100)
        .await
        .expect("forgetting should succeed");
    let withdrawn = guests
        .core
        .withdraw_unused_invitations(100)
        .await
        .expect("withdrawing should succeed");
    guests.settle().await;

    (forgotten, withdrawn)
}

#[tokio::test]
async fn the_guests_an_account_joined_as_are_forgotten_once_the_account_is_deleted() {
    // given: marta and bo joined the loom as themselves, and priya under her name
    let guests = guests().await;
    signed_up(&guests.core, "account_marta", "Marta Weiss").await;
    signed_up(&guests.core, "account_bo", "Bo Berg").await;
    let link = a_link_to(&guests, "copy_loom").await;
    joins_as(&guests, "account_marta", &link).await;
    joins_as(&guests, "account_bo", &link).await;
    joins(&guests, &link, "Priya").await;

    // when: marta's account is deleted
    guests
        .told(told_of(
            accounts_contract::DELETED,
            "account",
            "account_marta",
            7,
            json!({ "version": 7, "name": "DELETED" }),
        ))
        .await;

    // then: her guest is forgotten, and the others stay
    let mut left = who_joined_the_loom(&guests).await;
    left.sort();
    assert_eq!(left, [Some("Bo Berg".to_owned()), Some("Priya".to_owned())]);
}

#[tokio::test]
async fn a_guest_is_forgotten_90_days_after_their_last_request_and_one_active_since_is_kept() {
    // given: priya and jonas joined the loom under their names
    let guests = guests().await;
    let link = a_link_to(&guests, "copy_loom").await;
    let joined_at = guests.clock.now();
    joins(&guests, &link, "Priya").await;
    let jonas = joins(&guests, &link, "Jonas").await;
    // and: jonas made a request five days later
    guests.clock.set(joined_at + Duration::days(5));
    asks_as_guest(&guests, &jonas).await;

    // when: the chore runs a day before 90 days have passed since they joined
    let early = chore_runs_at(
        &guests,
        joined_at + guests_core::INACTIVE_KEPT_FOR - Duration::days(1),
    )
    .await;

    // then: both are kept
    assert_eq!(early, (0, 0));
    assert_eq!(who_joined_the_loom(&guests).await.len(), 2);

    // when: it runs a day after
    let late = chore_runs_at(
        &guests,
        joined_at + guests_core::INACTIVE_KEPT_FOR + Duration::days(1),
    )
    .await;

    // then: priya is forgotten, and jonas, active since, is kept, and so is the link he joined through
    assert_eq!(late, (1, 0));
    assert_eq!(
        who_joined_the_loom(&guests).await,
        [Some("Jonas".to_owned())]
    );
    assert_eq!(links_working(&guests).await, [true]);
}

#[tokio::test]
async fn a_link_nobody_is_left_of_is_withdrawn_90_days_after_it_was_made_and_one_an_account_joined_is_kept()
 {
    // given: a link nobody joined, and one marta joined as herself
    let guests = guests().await;
    signed_up(&guests.core, "account_marta", "Marta Weiss").await;
    let made_at = guests.clock.now();
    a_link_to(&guests, "copy_loom").await;
    let joined = a_link_to(&guests, "copy_loom").await;
    joins_as(&guests, "account_marta", &joined).await;

    // when: the chore runs a day before 90 days have passed since they were made
    let early = chore_runs_at(
        &guests,
        made_at + guests_core::INACTIVE_KEPT_FOR - Duration::days(1),
    )
    .await;

    // then: both links work
    assert_eq!(early, (0, 0));
    assert_eq!(links_working(&guests).await, [true, true]);

    // when: it runs a day after
    let late = chore_runs_at(
        &guests,
        made_at + guests_core::INACTIVE_KEPT_FOR + Duration::days(1),
    )
    .await;

    // then: the one nobody joined is withdrawn, and the one marta joined still works
    assert_eq!(late, (0, 1));
    let mut working = links_working(&guests).await;
    working.sort();
    assert_eq!(working, [false, true]);
}
