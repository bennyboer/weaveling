use axum::http::StatusCode;
use axum::http::header::COOKIE;
use axum_test::TestResponse;
use clock::Clock;
use guests_contract::{
    ConsentRequest, GuestInvitationDTO, JoinAsGuestRequest, SignedInGuestDTO, purpose,
};
use time::Duration;

use crate::support::{Guests, IssuingAnswer, an_invitation, guest_session_set, guests, heard_of};

/// A link ada made to the copy.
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

/// Priya joining through the link, with the address given and consenting as asked; the cookie of her session.
async fn priya_joins(
    guests: &Guests,
    link: &GuestInvitationDTO,
    email: Option<&str>,
    consents: &[&str],
) -> String {
    let joined = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: link.token.clone().expect("a link made has a token"),
            name: "Priya".to_owned(),
            email: email.map(str::to_owned),
            password: None,
            consents: consents.iter().map(|named| (*named).to_owned()).collect(),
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

/// What the guest signed in through the session consents to.
async fn consents_in(guests: &Guests, session: &str) -> Vec<String> {
    guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, session)
        .await
        .json::<SignedInGuestDTO>()
        .consents
}

/// The guest signed in through the session consenting to mentions by mail, or no more.
async fn consenting(guests: &Guests, session: &str, given: bool) -> TestResponse {
    consenting_to(guests, session, purpose::MENTIONS_BY_MAIL, given).await
}

/// The guest signed in through the session consenting to a purpose, or no more.
async fn consenting_to(guests: &Guests, session: &str, named: &str, given: bool) -> TestResponse {
    let consented = guests
        .anyone()
        .put(&format!("/guests/current/consents/{named}"))
        .add_header(COOKIE, session)
        .json(&ConsentRequest { given })
        .await;
    guests.settle().await;

    consented
}

/// The link withdrawn, and long after deleted and forgotten, and whoever joined through it with it.
async fn forgotten(guests: &Guests, link: &GuestInvitationDTO) {
    guests
        .as_("account_ada")
        .post(&format!("/guests/invitations/{}/withdrawn", link.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;
    let withdrawn_at = guests.clock.now();
    guests
        .clock
        .set(withdrawn_at + guests_core::ENDED_KEPT_FOR + Duration::days(1));
    guests
        .core
        .delete_ended(100)
        .await
        .expect("deleting should succeed");
    guests.settle().await;
    guests.clock.set(
        withdrawn_at
            + guests_core::ENDED_KEPT_FOR
            + guests_core::DELETED_KEPT_FOR
            + Duration::days(2),
    );
    guests
        .core
        .forget_deleted(100)
        .await
        .expect("forgetting should succeed");
    guests.settle().await;
}

#[tokio::test]
async fn a_consent_given_on_one_copy_holds_on_every_copy_of_the_project_and_on_no_other() {
    // given: the weft, another copy of the loom project, and links to it, the loom and the shuttle
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let (loom, weft, shuttle) = (
        a_link_to(&guests, "copy_loom").await,
        a_link_to(&guests, "copy_weft").await,
        a_link_to(&guests, "copy_shuttle").await,
    );

    // when: priya joins the loom, ticking mentions by mail
    let on_the_loom = priya_joins(
        &guests,
        &loom,
        Some("priya@example.org"),
        &[purpose::MENTIONS_BY_MAIL],
    )
    .await;

    // then: she consents to them
    assert_eq!(
        consents_in(&guests, &on_the_loom).await,
        vec![purpose::MENTIONS_BY_MAIL]
    );

    // when: she joins the weft with her address written otherwise, and the shuttle, leaving the box unticked
    let on_the_weft = priya_joins(&guests, &weft, Some("Priya@Example.org"), &[]).await;
    let on_the_shuttle = priya_joins(&guests, &shuttle, Some("priya@example.org"), &[]).await;

    // then: on the weft her consent holds, as it is the same project's
    assert_eq!(
        consents_in(&guests, &on_the_weft).await,
        vec![purpose::MENTIONS_BY_MAIL]
    );
    // and: on the shuttle, another project's, she consents to nothing
    assert!(consents_in(&guests, &on_the_shuttle).await.is_empty());
}

#[tokio::test]
async fn a_guest_allows_being_invited_again_on_joining_and_takes_it_back_from_their_menu() {
    // given: the loom and the weft of one project, and links to them
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let (loom, weft) = (
        a_link_to(&guests, "copy_loom").await,
        a_link_to(&guests, "copy_weft").await,
    );

    // when: priya joins the loom, allowing the authors to invite her again
    let on_the_loom = priya_joins(
        &guests,
        &loom,
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;

    // then: she consents to being invited again, on every copy of the project
    let on_the_weft = priya_joins(&guests, &weft, Some("priya@example.org"), &[]).await;
    for session in [&on_the_loom, &on_the_weft] {
        assert_eq!(
            consents_in(&guests, session).await,
            vec![purpose::INVITE_AGAIN]
        );
    }

    // when: she takes it back from her menu, and asks for mentions by mail instead
    consenting_to(&guests, &on_the_weft, purpose::INVITE_AGAIN, false)
        .await
        .assert_status(StatusCode::NO_CONTENT);
    consenting(&guests, &on_the_weft, true)
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: only mentions by mail are left, wherever she reads
    assert_eq!(
        consents_in(&guests, &on_the_loom).await,
        vec![purpose::MENTIONS_BY_MAIL]
    );
}

#[tokio::test]
async fn a_guest_without_an_address_or_consenting_to_a_purpose_there_is_not_consents_to_nothing() {
    // given: links to the loom
    let guests = guests().await;
    let (first, second) = (
        a_link_to(&guests, "copy_loom").await,
        a_link_to(&guests, "copy_loom").await,
    );

    // when: priya joins without an address, ticking mentions by mail, and again with one, naming a purpose there is not
    let without = priya_joins(&guests, &first, None, &[purpose::MENTIONS_BY_MAIL]).await;
    let unknown = priya_joins(&guests, &second, Some("priya@example.org"), &["telegrams"]).await;

    // then: she consents to nothing either way
    assert!(consents_in(&guests, &without).await.is_empty());
    assert!(consents_in(&guests, &unknown).await.is_empty());
}

#[tokio::test]
async fn whom_a_project_knows_is_kept_while_a_guest_of_theirs_is_and_forgotten_with_the_last() {
    // given: priya joined the loom ticking mentions by mail, and the weft of the same project without
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let (loom, weft) = (
        a_link_to(&guests, "copy_loom").await,
        a_link_to(&guests, "copy_weft").await,
    );
    priya_joins(
        &guests,
        &loom,
        Some("priya@example.org"),
        &[purpose::MENTIONS_BY_MAIL],
    )
    .await;
    priya_joins(&guests, &weft, Some("priya@example.org"), &[]).await;

    // when: the loom's link is forgotten, and her guest there with it, and she joins the loom again unticked
    forgotten(&guests, &loom).await;
    let again = a_link_to(&guests, "copy_loom").await;
    let back = priya_joins(&guests, &again, Some("priya@example.org"), &[]).await;

    // then: her consent is kept, as her guest on the weft is
    assert_eq!(
        consents_in(&guests, &back).await,
        vec![purpose::MENTIONS_BY_MAIL]
    );

    // when: those links are forgotten too, her guests with them, and she joins the loom once more unticked
    forgotten(&guests, &weft).await;
    forgotten(&guests, &again).await;
    let last = a_link_to(&guests, "copy_loom").await;
    let once_more = priya_joins(&guests, &last, Some("priya@example.org"), &[]).await;

    // then: she consents to nothing, as the project forgot her with her last guest
    assert!(consents_in(&guests, &once_more).await.is_empty());
}

#[tokio::test]
async fn whom_a_project_may_invite_again_is_kept_after_the_last_guest_of_theirs() {
    // given: priya joined the loom, allowing to be invited again
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    priya_joins(
        &guests,
        &loom,
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;

    // when: the link is forgotten, her only guest with it, and she joins the loom again unticked
    forgotten(&guests, &loom).await;
    let again = a_link_to(&guests, "copy_loom").await;
    let back = priya_joins(&guests, &again, Some("priya@example.org"), &[]).await;

    // then: she still allows it, as the project kept her
    assert_eq!(
        consents_in(&guests, &back).await,
        vec![purpose::INVITE_AGAIN]
    );
}

#[tokio::test]
async fn a_guest_consents_from_their_menu_for_every_copy_of_the_project_and_withdraws_it_there() {
    // given: priya joined the loom and the weft of the same project, ticking nothing
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let (loom, weft) = (
        a_link_to(&guests, "copy_loom").await,
        a_link_to(&guests, "copy_weft").await,
    );
    let on_the_loom = priya_joins(&guests, &loom, Some("priya@example.org"), &[]).await;
    let on_the_weft = priya_joins(&guests, &weft, Some("priya@example.org"), &[]).await;

    // when: she consents to mentions by mail on the loom
    consenting(&guests, &on_the_loom, true)
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: she consents to them on the weft too
    assert_eq!(
        consents_in(&guests, &on_the_weft).await,
        vec![purpose::MENTIONS_BY_MAIL]
    );

    // when: she withdraws it on the weft, twice
    consenting(&guests, &on_the_weft, false)
        .await
        .assert_status(StatusCode::NO_CONTENT);
    consenting(&guests, &on_the_weft, false)
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: she consents to nothing on the loom either
    assert!(consents_in(&guests, &on_the_loom).await.is_empty());
}

#[tokio::test]
async fn a_guest_who_left_no_address_is_not_found_to_consent() {
    // given: priya joined the loom without an address
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    let without = priya_joins(&guests, &loom, None, &[]).await;

    // when: she consents to mentions by mail
    let consented = consenting(&guests, &without, true).await;

    // then: it is not found, and she consents to nothing
    consented.assert_status(StatusCode::NOT_FOUND);
    assert!(consents_in(&guests, &without).await.is_empty());
}
