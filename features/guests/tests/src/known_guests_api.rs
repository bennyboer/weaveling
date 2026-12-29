use axum::http::StatusCode;
use axum::http::header::COOKIE;
use clock::Clock;
use guests_contract::{
    ForWhomDTO, GuestInvitationDTO, GuestInvitationEventDTO, InSubjectDTO, InvitedToDTO,
    IssuedInvitationResponse, JoinAsAccountRequest, JoinAsGuestRequest, JoinedGuestDTO,
    KnownGuestDTO, MakeGuestInvitationsRequest, MeantDTO, SignedInGuestDTO, ThroughDTO, purpose,
};

use guests_contract::refused;
use speech::Language;
use time::Duration;

use crate::support::{
    Guests, INVITED_TO, IssuingAnswer, an_invitation, following_link, forgotten, guest_session_set,
    guests, heard_of, named, on, refusal, signed_up,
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

/// A link ada made to the copy for one address.
async fn a_link_for(guests: &Guests, copy: &str, email: &str) -> GuestInvitationDTO {
    let invited = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on(copy),
            password: None,
            for_whom: ForWhomDTO::People {
                emails: vec![email.to_owned()],
                language: None,
                known: Vec::new(),
            },
        })
        .await
        .json::<Vec<IssuedInvitationResponse>>();
    guests.settle().await;

    invited[0].invitation.clone()
}

/// Someone joining through the link under a name, with the address and consents given;
/// the cookie of their session.
async fn joins(
    guests: &Guests,
    link: &GuestInvitationDTO,
    name: &str,
    email: Option<&str>,
    consents: &[&str],
) -> String {
    guests.clock.set(guests.clock.now() + Duration::minutes(1));
    let joined = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: link.token.clone().expect("a link made has a token"),
            name: name.to_owned(),
            email: email.map(str::to_owned),
            password: None,
            consents: consents.iter().map(|named| (*named).to_owned()).collect(),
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

/// The known guests around the copy, as an account asks for them.
async fn known_around(guests: &Guests, account: &str, copy: &str) -> Vec<KnownGuestDTO> {
    guests
        .as_(account)
        .get(&format!("/guests/known?subject=reading_copy:{copy}"))
        .await
        .json::<Vec<KnownGuestDTO>>()
}

/// The names of the known guests around the loom once ada invited the address a minute later.
async fn contacted_last(guests: &Guests, email: &str) -> Vec<Option<String>> {
    guests.clock.set(guests.clock.now() + Duration::minutes(1));
    a_link_for(guests, "copy_loom", email).await;

    names(&known_around(guests, "account_ada", "copy_loom").await)
}

fn names(known: &[KnownGuestDTO]) -> Vec<Option<String>> {
    known.iter().map(|known| known.name.clone()).collect()
}

#[tokio::test]
async fn the_owners_find_whom_they_may_invite_again_and_no_one_else() {
    // given: the loom and the weft of one project, named, and marta's account
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    named(&guests.core, "copy_weft", "Chapters 4–6").await;
    signed_up(&guests.core, "account_marta", "Marta Weiss").await;
    let (loom, weft) = (
        a_link_to(&guests, "copy_loom").await,
        a_link_to(&guests, "copy_weft").await,
    );
    // and: priya joined both, allowing to be invited again, and lena the loom without allowing it
    joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    joins(&guests, &weft, "Priya", Some("priya@example.org"), &[]).await;
    joins(&guests, &loom, "Lena", Some("lena@example.org"), &[]).await;
    // and: tomas joined through a link made for his address, allowing it, and jonas without an address
    let for_tomas = a_link_for(&guests, "copy_loom", "tomas@example.net").await;
    joins(
        &guests,
        &for_tomas,
        "Tomas",
        Some("tomas@example.net"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    joins(&guests, &loom, "Jonas", None, &[]).await;
    // and: marta joined the weft as her account
    guests.clock.set(guests.clock.now() + Duration::minutes(1));
    guests
        .as_("account_marta")
        .post("/guests/join/as-account")
        .json(&JoinAsAccountRequest {
            token: weft.token.clone().expect("a link made has a token"),
            password: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;

    // when: ada, an owner, asks for the known guests around the loom
    let known = known_around(&guests, "account_ada", "copy_loom").await;

    // then: priya, tomas and marta are listed, the last contacted last
    assert_eq!(
        names(&known),
        [
            Some("Priya".to_owned()),
            Some("Tomas".to_owned()),
            Some("Marta Weiss".to_owned())
        ]
    );
    // and: priya with both copies she read, and no address, as she typed it herself
    assert_eq!(known[0].copies, ["Chapters 1–3", "Chapters 4–6"]);
    assert_eq!(known[0].invited_address, None);
    // and: tomas with the address ada invited
    assert_eq!(
        known[1].invited_address.as_deref(),
        Some("tomas@example.net")
    );
    // and: marta as an account
    assert!(known[2].with_account);
    // and: otto, an author, finds the same
    assert_eq!(
        names(&known_around(&guests, "account_otto", "copy_loom").await),
        names(&known)
    );
}

#[tokio::test]
async fn inviting_a_known_guests_address_contacts_them_again() {
    // given: priya joined the loom, then tomas through a link made for his address, both allowing to be invited again
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let for_tomas = a_link_for(&guests, "copy_loom", "tomas@example.net").await;
    joins(
        &guests,
        &for_tomas,
        "Tomas",
        Some("tomas@example.net"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    // when: ada invites priya's address
    let after_priya = contacted_last(&guests, "priya@example.org").await;

    // then: priya was contacted last
    assert_eq!(
        after_priya,
        [Some("Tomas".to_owned()), Some("Priya".to_owned())]
    );

    // when: ada invites tomas's address, his first link joined through already
    let after_tomas = contacted_last(&guests, "tomas@example.net").await;

    // then: tomas was contacted last
    assert_eq!(
        after_tomas,
        [Some("Priya".to_owned()), Some("Tomas".to_owned())]
    );

    // when: ada invites priya's address again, her link shared with her again
    let shared_again = contacted_last(&guests, "priya@example.org").await;

    // then: priya was contacted last again
    assert_eq!(
        shared_again,
        [Some("Tomas".to_owned()), Some("Priya".to_owned())]
    );
}

#[tokio::test]
async fn a_known_guest_outliving_their_guests_is_listed_by_the_name_they_last_gave() {
    // given: priya joined the loom, named, through a link made for her address, allowing to be invited again
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    let for_priya = a_link_for(&guests, "copy_loom", "priya@example.org").await;
    let session = joins(
        &guests,
        &for_priya,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;

    // when: she renames herself
    guests
        .anyone()
        .put("/guests/current/name")
        .add_header(COOKIE, &session)
        .json(&guests_contract::RenameGuestRequest {
            name: "Priya Raman".to_owned(),
        })
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // then: the owners find her by her new name
    assert_eq!(
        names(&known_around(&guests, "account_ada", "copy_loom").await),
        [Some("Priya Raman".to_owned())]
    );

    // when: her link is forgotten, and her only guest with it
    forgotten(&guests, &for_priya).await;

    // then: she is still listed, by the name she last gave, with the copy she read and the address invited
    let known = known_around(&guests, "account_ada", "copy_loom").await;
    assert_eq!(names(&known), [Some("Priya Raman".to_owned())]);
    assert_eq!(known[0].copies, ["Chapters 1–3"]);
    assert_eq!(
        known[0].invited_address.as_deref(),
        Some("priya@example.org")
    );
}

#[tokio::test]
async fn a_known_guest_without_a_guest_left_is_forgotten_90_days_after_they_were_last_contacted() {
    // given: priya joined the loom through a link made for her address, allowing to be invited again
    let guests = guests().await;
    let for_priya = a_link_for(&guests, "copy_loom", "priya@example.org").await;
    joins(
        &guests,
        &for_priya,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let contacted_at = guests.clock.now();
    // and: her link was forgotten, and her only guest with it
    forgotten(&guests, &for_priya).await;
    let forgetting_at = |since_contacted: Duration| {
        let guests = &guests;
        async move {
            guests.clock.set(contacted_at + since_contacted);
            let forgotten = guests
                .core
                .forget_uncontacted_known_guests(100)
                .await
                .expect("forgetting should succeed");
            guests.settle().await;

            forgotten
        }
    };

    // when: the chore runs a day before 90 days have passed since she was contacted
    let early = forgetting_at(guests_core::UNCONTACTED_KEPT_FOR - Duration::days(1)).await;

    // then: she is kept
    assert_eq!(early, 0);
    assert_eq!(
        names(&known_around(&guests, "account_ada", "copy_loom").await),
        [Some("Priya".to_owned())]
    );

    // when: it runs a day after
    let late = forgetting_at(guests_core::UNCONTACTED_KEPT_FOR + Duration::days(1)).await;

    // then: she is forgotten, and listed no more
    assert_eq!(late, 1);
    assert!(
        known_around(&guests, "account_ada", "copy_loom")
            .await
            .is_empty()
    );
}

/// Whether the session still signs its guest in.
async fn signs_in(guests: &Guests, session: &str) -> bool {
    guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, session)
        .await
        .status_code()
        == StatusCode::OK
}

/// The guest signed in through the session asks to be forgotten.
async fn forgets_themselves(guests: &Guests, session: &str) {
    guests
        .anyone()
        .delete("/guests/current")
        .add_header(COOKIE, session)
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;
}

#[tokio::test]
async fn a_guest_forgetting_themselves_leaves_every_copy_of_the_project_and_is_known_no_more() {
    // given: priya joined the loom and the weft of one project by her address, allowing to be invited again
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let (loom, weft) = (
        a_link_to(&guests, "copy_loom").await,
        a_link_to(&guests, "copy_weft").await,
    );
    let on_the_loom = joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let on_the_weft = joins(&guests, &weft, "Priya", Some("priya@example.org"), &[]).await;
    // and: lena joined the loom, allowing it too
    let lenas = joins(
        &guests,
        &loom,
        "Lena",
        Some("lena@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;

    // when: priya asks to be forgotten on the loom
    forgets_themselves(&guests, &on_the_loom).await;

    // then: neither of her sessions signs her in any more, while lena's still does
    assert!(!signs_in(&guests, &on_the_loom).await);
    assert!(!signs_in(&guests, &on_the_weft).await);
    assert!(signs_in(&guests, &lenas).await);
    // and: the owners find only lena among whom they may invite again
    assert_eq!(
        names(&known_around(&guests, "account_ada", "copy_loom").await),
        [Some("Lena".to_owned())]
    );
    // and: joining again, unticked, she consents to nothing, as the project knows her no more
    let again = a_link_to(&guests, "copy_loom").await;
    let back = joins(&guests, &again, "Priya", Some("priya@example.org"), &[]).await;
    let signed_in = guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, &back)
        .await
        .json::<SignedInGuestDTO>();
    assert!(signed_in.consents.is_empty());
}

#[tokio::test]
async fn a_guest_forgetting_themselves_tells_whether_their_comments_are_to_be_deleted_too() {
    // given: priya joined the loom and the weft of one project by her address, and lena joined the loom
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let (loom, weft) = (
        a_link_to(&guests, "copy_loom").await,
        a_link_to(&guests, "copy_weft").await,
    );
    let priyas = joins(&guests, &loom, "Priya", Some("priya@example.org"), &[]).await;
    joins(&guests, &weft, "Priya", Some("priya@example.org"), &[]).await;
    let lenas = joins(&guests, &loom, "Lena", Some("lena@example.org"), &[]).await;

    // when: priya asks to be forgotten with her comments
    guests
        .anyone()
        .delete("/guests/current?delete_comments=true")
        .add_header(COOKIE, &priyas)
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // then: both guests she joined as are told forgotten, their comments to be deleted
    assert_eq!(guests.forgotten_deleting_comments(), [true, true]);

    // when: lena asks to be forgotten, keeping hers
    forgets_themselves(&guests, &lenas).await;

    // then: she is told forgotten, her comments kept
    assert_eq!(guests.forgotten_deleting_comments(), [true, true, false]);
}

#[tokio::test]
async fn a_guest_without_an_address_forgetting_themselves_forgets_that_guest_alone() {
    // given: priya joined the loom twice without leaving an address
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    let first = joins(&guests, &loom, "Priya", None, &[]).await;
    let second = joins(&guests, &loom, "Priya", None, &[]).await;

    // when: she asks to be forgotten through the first
    forgets_themselves(&guests, &first).await;

    // then: the first signs her in no more, while the second, known by nothing that ties them, still does
    assert!(!signs_in(&guests, &first).await);
    assert!(signs_in(&guests, &second).await);
}

/// The ids of the links to the copy, as ada finds them.
async fn links_on(guests: &Guests, copy: &str) -> Vec<String> {
    guests
        .as_("account_ada")
        .get(&format!("/guests/invitations?subject=reading_copy:{copy}"))
        .await
        .json::<Vec<GuestInvitationDTO>>()
        .into_iter()
        .map(|link| link.id)
        .collect()
}

#[tokio::test]
async fn an_owner_removing_a_known_guest_entirely_forgets_them_as_if_they_had_asked() {
    // given: priya joined the loom through a link made for her address, allowing to be invited again,
    // and the weft of the same project through a link for anyone
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let for_priya = a_link_for(&guests, "copy_loom", "priya@example.org").await;
    let weft = a_link_to(&guests, "copy_weft").await;
    let on_the_loom = joins(
        &guests,
        &for_priya,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let on_the_weft = joins(&guests, &weft, "Priya", Some("priya@example.org"), &[]).await;
    let priya = known_around(&guests, "account_ada", "copy_loom").await[0]
        .id
        .clone();
    assert_eq!(
        links_on(&guests, "copy_loom").await,
        std::slice::from_ref(&for_priya.id)
    );

    // when: bea, a reader, tries to remove her entirely
    let by_a_reader = guests
        .as_("account_bea")
        .delete(&format!("/guests/known/{priya}/entirely"))
        .await;

    // then: she is refused
    assert_eq!(by_a_reader.status_code(), StatusCode::FORBIDDEN);

    // when: ada removes her entirely
    guests
        .as_("account_ada")
        .delete(&format!("/guests/known/{priya}/entirely"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // then: neither of her sessions signs her in any more
    assert!(!signs_in(&guests, &on_the_loom).await);
    assert!(!signs_in(&guests, &on_the_weft).await);
    // and: what she gave stays with the authors, as only she may ask for it to go
    assert_eq!(guests.forgotten_deleting_comments(), [false, false]);
    // and: she is listed no more, nor is the link made for her address, while the link for anyone stays
    assert!(
        known_around(&guests, "account_ada", "copy_loom")
            .await
            .is_empty()
    );
    assert!(links_on(&guests, "copy_loom").await.is_empty());
    assert_eq!(links_on(&guests, "copy_weft").await, [weft.id]);
    // and: removing her again finds nobody
    assert_eq!(
        guests
            .as_("account_ada")
            .delete(&format!("/guests/known/{priya}/entirely"))
            .await
            .status_code(),
        StatusCode::NOT_FOUND
    );
}

/// Someone signed out following the link to forget them in a mail, asking the project not to invite them again.
async fn forgetting_and_blocking_by(guests: &Guests, token: &str) -> StatusCode {
    let forgetting = guests
        .anyone()
        .post("/guests/forget")
        .json(&serde_json::json!({ "token": token, "block": true }))
        .await
        .status_code();
    guests.settle().await;

    forgetting
}

/// Someone signed out following the link to forget them in a mail.
async fn forgetting_by(guests: &Guests, token: &str) -> StatusCode {
    let forgetting = guests
        .anyone()
        .post("/guests/forget")
        .json(&serde_json::json!({ "token": token }))
        .await
        .status_code();
    guests.settle().await;

    forgetting
}

#[tokio::test]
async fn the_link_in_an_invitation_mail_tells_the_comments_to_be_deleted_where_asked() {
    // given: priya joined the loom through a link made for her address
    let guests = guests().await;
    let for_priya = a_link_for(&guests, "copy_loom", "priya@example.org").await;
    joins(&guests, &for_priya, "Priya", Some("priya@example.org"), &[]).await;
    let token = guests.forget_token_of(&for_priya.id).await;

    // when: the link in the mail is followed, asking for her comments to be deleted
    guests
        .anyone()
        .post("/guests/forget")
        .json(&serde_json::json!({ "token": token, "delete_comments": true }))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // then: she is told forgotten, her comments to be deleted
    assert_eq!(guests.forgotten_deleting_comments(), [true]);
}

#[tokio::test]
async fn the_link_in_an_invitation_mail_forgets_whoever_it_was_meant_for_as_if_they_had_asked() {
    // given: priya joined the loom through a link made for her address, allowing to be invited again,
    // and the weft of the same project through a link for anyone
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let for_priya = a_link_for(&guests, "copy_loom", "priya@example.org").await;
    let weft = a_link_to(&guests, "copy_weft").await;
    let on_the_loom = joins(
        &guests,
        &for_priya,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let on_the_weft = joins(&guests, &weft, "Priya", Some("priya@example.org"), &[]).await;
    let token = guests.forget_token_of(&for_priya.id).await;

    // when: a token cut short, and one with another secret, are followed
    let cut_short = forgetting_by(&guests, &token[..token.len() - 4]).await;
    let made_up = forgetting_by(&guests, &format!("{}.made-up", for_priya.id)).await;

    // then: they lead nowhere, and nothing is forgotten
    assert_eq!(cut_short, StatusCode::NOT_FOUND);
    assert_eq!(made_up, StatusCode::NOT_FOUND);
    assert!(signs_in(&guests, &on_the_loom).await);

    // when: the link in the mail is followed
    let forgetting = forgetting_by(&guests, &token).await;

    // then: neither of her sessions signs her in any more, and the link made for her address is gone
    assert_eq!(forgetting, StatusCode::NO_CONTENT);
    assert!(!signs_in(&guests, &on_the_loom).await);
    assert!(!signs_in(&guests, &on_the_weft).await);
    assert!(links_on(&guests, "copy_loom").await.is_empty());
    // and: she is known no more
    assert!(
        known_around(&guests, "account_ada", "copy_loom")
            .await
            .is_empty()
    );
    // and: the link followed again leads nowhere
    assert_eq!(forgetting_by(&guests, &token).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_link_in_an_invitation_mail_forgets_the_invitation_though_nobody_joined_through_it() {
    // given: ada invited lena's address to the loom, and lena never joined
    let guests = guests().await;
    let for_lena = a_link_for(&guests, "copy_loom", "lena@example.org").await;
    let token = guests.forget_token_of(&for_lena.id).await;

    // when: lena follows the link to forget her
    let forgetting = forgetting_by(&guests, &token).await;

    // then: the link made for her address is gone
    assert_eq!(forgetting, StatusCode::NO_CONTENT);
    assert!(links_on(&guests, "copy_loom").await.is_empty());
    // and: no project is told it may not invite her again
    assert_eq!(guests.prevented_from_inviting_again(), []);
}

#[tokio::test]
async fn the_link_in_an_invitation_mail_followed_not_to_be_invited_again_tells_inviting_again_prevented_by_the_digest_alone()
 {
    // given: ada invited lena's address to the loom
    let guests = guests().await;
    let for_lena = a_link_for(&guests, "copy_loom", "lena@example.org").await;
    let token = guests.forget_token_of(&for_lena.id).await;

    // when: lena follows the link to forget her, asking the loom not to invite her again
    let forgetting = forgetting_and_blocking_by(&guests, &token).await;

    // then: the link made for her address is gone
    assert_eq!(forgetting, StatusCode::NO_CONTENT);
    assert!(links_on(&guests, "copy_loom").await.is_empty());
    // and: the loom is told it may not invite her again, by her address's digest, never by her address
    assert_eq!(
        guests.prevented_from_inviting_again(),
        [GuestInvitationEventDTO::InvitingAgainPrevented {
            project: "project_loom".to_owned(),
            address_digest: guests.digest_of("lena@example.org"),
        }]
    );
}

#[tokio::test]
async fn only_the_owners_and_authors_find_the_known_guests() {
    // given: priya joined the loom, allowing to be invited again
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;

    // when: bea, a reader, asks for them
    let by_a_reader = guests
        .as_("account_bea")
        .get("/guests/known?subject=reading_copy:copy_loom")
        .await;

    // then: she is refused, as only owners and authors may
    assert_eq!(by_a_reader.status_code(), StatusCode::FORBIDDEN);
    assert_eq!(refusal(&by_a_reader), refused::INVITATIONS_FOR_AUTHORS);

    // when: someone outside the project asks for them
    let by_a_stranger = guests
        .as_("account_stranger")
        .get("/guests/known?subject=reading_copy:copy_loom")
        .await;

    // then: they are told there is nothing there
    assert_eq!(by_a_stranger.status_code(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn known_guests_of_a_project_are_found_without_a_copy_by_its_owners_and_authors() {
    // given: priya joined the loom, allowing to be invited again, and lena without allowing it
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    joins(&guests, &loom, "Lena", Some("lena@example.org"), &[]).await;

    // when: ada asks for the known guests of the project, no copy named
    let known = guests
        .as_("account_ada")
        .get("/guests/known?project=project_loom")
        .await
        .json::<Vec<KnownGuestDTO>>();

    // then: priya is found, as she may be invited again, standing in no copy as none was asked around
    assert_eq!(names(&known), [Some("Priya".to_owned())]);
    assert_eq!(known[0].in_subject, None);

    // when: bea, a reader, and someone outside the project ask
    let by_a_reader = guests
        .as_("account_bea")
        .get("/guests/known?project=project_loom")
        .await;
    let by_a_stranger = guests
        .as_("account_stranger")
        .get("/guests/known?project=project_loom")
        .await;

    // then: the reader is refused, and the stranger told there is nothing there
    assert_eq!(by_a_reader.status_code(), StatusCode::FORBIDDEN);
    assert_eq!(refusal(&by_a_reader), refused::INVITATIONS_FOR_AUTHORS);
    assert_eq!(by_a_stranger.status_code(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn known_guests_are_asked_around_a_subject_or_of_a_project_never_both_nor_neither() {
    // given: the loom
    let guests = guests().await;
    a_link_to(&guests, "copy_loom").await;

    // when: ada asks naming both, and naming neither
    let both = guests
        .as_("account_ada")
        .get("/guests/known?subject=reading_copy:copy_loom&project=project_loom")
        .await;
    let neither = guests.as_("account_ada").get("/guests/known").await;

    // then: each is a bad request
    assert_eq!(both.status_code(), StatusCode::BAD_REQUEST);
    assert_eq!(neither.status_code(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_known_guest_forgotten_only_from_the_list_keeps_reading_but_is_offered_no_more() {
    // given: priya joined the loom, allowing to be invited again and to be mailed when mentioned
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    let session = joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN, purpose::MENTIONS_BY_MAIL],
    )
    .await;
    let priya = known_around(&guests, "account_ada", "copy_loom").await[0]
        .id
        .clone();

    // when: bea, a reader, tries to forget her
    let by_a_reader = guests
        .as_("account_bea")
        .delete(&format!("/guests/known/{priya}"))
        .await;

    // then: she is refused
    assert_eq!(by_a_reader.status_code(), StatusCode::FORBIDDEN);

    // when: ada forgets her only from the list
    guests
        .as_("account_ada")
        .delete(&format!("/guests/known/{priya}"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // then: she is listed no more
    assert!(
        known_around(&guests, "account_ada", "copy_loom")
            .await
            .is_empty()
    );
    // and: she still reads, consenting to nothing any more
    let signed_in = guests
        .anyone()
        .get("/guests/sessions/current")
        .add_header(COOKIE, &session)
        .await
        .json::<SignedInGuestDTO>();
    assert_eq!(signed_in.name, "Priya");
    assert!(signed_in.consents.is_empty());
    // and: forgetting her again finds nobody
    assert_eq!(
        guests
            .as_("account_ada")
            .delete(&format!("/guests/known/{priya}"))
            .await
            .status_code(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_known_guest_forgotten_who_joins_again_is_listed_as_they_joined_again() {
    // given: priya joined the loom, allowing to be invited again
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    // and: she was contacted again and again, so she is known a while
    contacted_last(&guests, "priya@example.org").await;
    contacted_last(&guests, "priya@example.org").await;
    let priya = known_around(&guests, "account_ada", "copy_loom").await[0]
        .id
        .clone();
    // and: ada forgot her
    guests
        .as_("account_ada")
        .delete(&format!("/guests/known/{priya}"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // when: she joins again under another name before her forgetting is heard
    joins(
        &guests,
        &loom,
        "Priyanka",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;

    // then: she is listed by the name she joined again with
    assert_eq!(
        names(&known_around(&guests, "account_ada", "copy_loom").await),
        vec![Some("Priyanka".to_owned())],
        "what was kept of her before she was forgotten must not stand in for her"
    );
}

#[tokio::test]
async fn a_guest_who_takes_back_being_invited_again_leaves_the_list_until_they_allow_it_again() {
    // given: priya joined the loom, allowing to be invited again
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    let session = joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let consenting = |given: bool| {
        let session = session.clone();
        let guests = &guests;
        async move {
            guests
                .anyone()
                .put(&format!(
                    "/guests/current/consents/{}",
                    purpose::INVITE_AGAIN
                ))
                .add_header(COOKIE, &session)
                .json(&guests_contract::ConsentRequest { given })
                .await
                .assert_status(StatusCode::NO_CONTENT);
            guests.settle().await;
        }
    };

    // when: she takes it back from her menu
    consenting(false).await;

    // then: she is listed no more
    assert!(
        known_around(&guests, "account_ada", "copy_loom")
            .await
            .is_empty()
    );

    // when: she allows it again
    consenting(true).await;

    // then: she is listed again
    assert_eq!(
        names(&known_around(&guests, "account_ada", "copy_loom").await),
        [Some("Priya".to_owned())]
    );
}

/// The known guests picked, by their ids, invited by ada to the copy; the answer as it came.
async fn known_invited(guests: &Guests, copy: &str, known: &[&str]) -> axum_test::TestResponse {
    let invited = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on(copy),
            password: None,
            for_whom: ForWhomDTO::People {
                emails: Vec::new(),
                language: Some("en".to_owned()),
                known: known.iter().map(|id| (*id).to_owned()).collect(),
            },
        })
        .await;
    guests.settle().await;

    invited
}

#[tokio::test]
async fn a_known_guest_picked_is_invited_at_their_own_address_in_their_language_never_told() {
    // given: priya joined the loom through a link for anyone, leaving her address, speaking German,
    // and allowing to be invited again
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let loom = a_link_to(&guests, "copy_loom").await;
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: loom.token.clone().expect("a link made has a token"),
            name: "Priya".to_owned(),
            email: Some("priya@example.org".to_owned()),
            password: None,
            consents: vec![purpose::INVITE_AGAIN.to_owned()],
            language: Some("de".to_owned()),
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;
    let priya = known_around(&guests, "account_ada", "copy_loom").await[0]
        .id
        .clone();

    // when: ada picks her to read the weft
    let invited = known_invited(&guests, "copy_weft", &[&priya]).await;

    // then: one link is made for her, shown by her name and never by the address she gave
    invited.assert_status(StatusCode::CREATED);
    assert!(!invited.text().contains("priya@example.org"));
    let made = invited.json::<Vec<IssuedInvitationResponse>>();
    assert_eq!(made.len(), 1);
    assert_eq!(
        made[0].invitation.meant,
        MeantDTO::KnownGuest {
            name: Some("Priya".to_owned())
        }
    );
    // and: it is mailed in German, the language she joined with, though ada picked English
    assert_eq!(
        guests.languages_told(&made[0].invitation.id).await,
        [Some(Language::German)]
    );
    // and: the weft's links show it so too
    let listed = links_on_as_listed(&guests, "copy_weft").await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].meant, made[0].invitation.meant);
}

#[tokio::test]
async fn a_known_guest_invited_at_an_address_the_owners_gave_is_shown_by_it() {
    // given: priya joined the loom through a link made for her address, allowing to be invited again
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let for_priya = a_link_for(&guests, "copy_loom", "priya@example.org").await;
    joins(
        &guests,
        &for_priya,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let priya = known_around(&guests, "account_ada", "copy_loom").await[0]
        .id
        .clone();

    // when: ada picks her to read the weft
    let invited = known_invited(&guests, "copy_weft", &[&priya]).await;

    // then: the link made for her shows the address ada invited before, as a known guest's
    let made = invited.json::<Vec<IssuedInvitationResponse>>();
    assert_eq!(
        made[0].invitation.meant,
        MeantDTO::Address {
            email: "priya@example.org".to_owned(),
            known: true
        }
    );
}

#[tokio::test]
async fn a_known_guest_picked_whose_address_is_typed_too_gets_one_link_shown_by_it() {
    // given: priya joined the loom through a link for anyone, leaving her address, allowing to be invited again
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    let loom = a_link_to(&guests, "copy_loom").await;
    joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let priya = known_around(&guests, "account_ada", "copy_loom").await[0]
        .id
        .clone();

    // when: ada picks her and types her address too
    let made = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on("copy_weft"),
            password: None,
            for_whom: ForWhomDTO::People {
                emails: vec!["priya@example.org".to_owned()],
                language: None,
                known: vec![priya],
            },
        })
        .await
        .json::<Vec<IssuedInvitationResponse>>();

    // then: one link is made, shown by the address ada typed herself, as a known guest's
    assert_eq!(made.len(), 1);
    assert_eq!(
        made[0].invitation.meant,
        MeantDTO::Address {
            email: "priya@example.org".to_owned(),
            known: true
        }
    );
}

#[tokio::test]
async fn someone_picked_who_is_no_known_guest_of_the_project_is_refused_and_nothing_is_made() {
    // given: priya, a known guest of the loom project, and the shuttle copy of another project
    let guests = guests().await;
    let loom = a_link_to(&guests, "copy_loom").await;
    joins(
        &guests,
        &loom,
        "Priya",
        Some("priya@example.org"),
        &[purpose::INVITE_AGAIN],
    )
    .await;
    let priya = known_around(&guests, "account_ada", "copy_loom").await[0]
        .id
        .clone();

    // expect: an id that names nobody, and priya picked for the other project's copy, are not found
    for (copy, picked) in [
        ("copy_loom", "not-a-known-guest"),
        ("copy_shuttle", priya.as_str()),
    ] {
        known_invited(&guests, copy, &[picked])
            .await
            .assert_status(StatusCode::NOT_FOUND);
    }
    // and: no link is made on the shuttle
    assert!(links_on_as_listed(&guests, "copy_shuttle").await.is_empty());
}

#[tokio::test]
async fn each_known_guest_tells_whether_they_joined_the_copy_asked_around_or_are_invited_to_it() {
    // given: priya and lena joined the loom through links made for their addresses,
    // allowing to be invited again, and the weft of the same project
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    for (name, email) in [("Priya", "priya@example.org"), ("Lena", "lena@example.org")] {
        let link = a_link_for(&guests, "copy_loom", email).await;
        joins(&guests, &link, name, Some(email), &[purpose::INVITE_AGAIN]).await;
    }
    let priya = standing_around(&guests, "copy_loom", "Priya").await;

    // expect: both joined the loom, and neither stands anywhere in the weft yet
    assert_eq!(priya.in_subject, Some(InSubjectDTO::Joined));
    assert_eq!(
        standing_around(&guests, "copy_weft", "Lena")
            .await
            .in_subject,
        None
    );

    // when: ada picks priya for the weft and types lena's address
    let picked = known_invited(&guests, "copy_weft", &[&priya.id]).await;
    a_link_for(&guests, "copy_weft", "lena@example.org").await;

    // then: both are invited to the weft
    for name in ["Priya", "Lena"] {
        assert_eq!(
            standing_around(&guests, "copy_weft", name).await.in_subject,
            Some(InSubjectDTO::Invited)
        );
    }

    // when: the link made for priya is withdrawn
    let made = picked.json::<Vec<IssuedInvitationResponse>>();
    guests
        .as_("account_ada")
        .post(&format!(
            "/guests/invitations/{}/withdrawn",
            made[0].invitation.id
        ))
        .await;
    guests.settle().await;

    // then: she stands nowhere in the weft again
    assert_eq!(
        standing_around(&guests, "copy_weft", "Priya")
            .await
            .in_subject,
        None
    );
}

#[tokio::test]
async fn a_known_account_picked_is_invited_as_itself_by_its_name_once_however_often_picked() {
    // given: marta joined the loom as her account, and the weft of the same project
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    signed_up(&guests.core, "account_marta", "Marta Weiss").await;
    let loom = a_link_to(&guests, "copy_loom").await;
    guests
        .as_("account_marta")
        .post("/guests/join/as-account")
        .json(&JoinAsAccountRequest {
            token: loom.token.clone().expect("a link made has a token"),
            password: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;
    let marta = standing_around(&guests, "copy_loom", "Marta Weiss").await;

    // when: ada picks her to read the weft, a minute later
    guests.clock.set(guests.clock.now() + Duration::minutes(1));
    let invited = known_invited(&guests, "copy_weft", &[&marta.id]).await;

    // then: one link is made for her account, shown by her name
    invited.assert_status(StatusCode::CREATED);
    let made = invited.json::<Vec<IssuedInvitationResponse>>();
    assert_eq!(made.len(), 1);
    assert_eq!(
        made[0].invitation.meant,
        MeantDTO::Account {
            name: Some("Marta Weiss".to_owned())
        }
    );
    // and: the weft's links show it so, and she stands invited to it, contacted again just now
    assert_eq!(
        links_on_as_listed(&guests, "copy_weft").await,
        vec![made[0].invitation.clone()]
    );
    let standing = standing_around(&guests, "copy_weft", "Marta Weiss").await;
    assert_eq!(standing.in_subject, Some(InSubjectDTO::Invited));
    assert_ne!(standing.last_contacted_at, marta.last_contacted_at);

    // when: ada picks her again
    let again = known_invited(&guests, "copy_weft", &[&marta.id]).await;

    // then: she keeps the link she has, and no second one is made
    assert_eq!(
        again.json::<Vec<IssuedInvitationResponse>>()[0]
            .invitation
            .id,
        made[0].invitation.id
    );
    assert_eq!(links_on_as_listed(&guests, "copy_weft").await.len(), 1);
}

#[tokio::test]
async fn a_link_made_for_a_known_account_lets_in_that_account_alone_as_itself() {
    // given: marta, who joined the loom as her account, picked by ada to read the weft,
    // and tomas, an account of the instance outside the project
    let guests = guests().await;
    heard_of(&guests.core, "copy_weft", "project_loom", None).await;
    signed_up(&guests.core, "account_marta", "Marta Weiss").await;
    signed_up(&guests.core, "account_tomas", "Tomas").await;
    let loom = a_link_to(&guests, "copy_loom").await;
    guests
        .as_("account_marta")
        .post("/guests/join/as-account")
        .json(&JoinAsAccountRequest {
            token: loom.token.clone().expect("a link made has a token"),
            password: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;
    let marta = standing_around(&guests, "copy_loom", "Marta Weiss").await;
    let made = known_invited(&guests, "copy_weft", &[&marta.id])
        .await
        .json::<Vec<IssuedInvitationResponse>>();
    let token = made[0]
        .invitation
        .token
        .clone()
        .expect("a link made has a token");

    // expect: marta, and someone signed out who would be asked to sign in, are told it is made for an account
    for following in [guests.as_("account_marta"), guests.anyone()] {
        assert!(matches!(
            following
                .post(INVITED_TO)
                .json(&following_link(&token))
                .await
                .json::<InvitedToDTO>(),
            InvitedToDTO::Open {
                for_account: true,
                ..
            }
        ));
    }
    // and: to tomas it is not there
    guests
        .as_("account_tomas")
        .post(INVITED_TO)
        .json(&following_link(&token))
        .await
        .assert_status(StatusCode::NOT_FOUND);

    // when: someone joins through it as a guest, and tomas as himself
    let as_a_guest = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: token.clone(),
            name: "Priya".to_owned(),
            email: None,
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await;
    let as_tomas = guests
        .as_("account_tomas")
        .post("/guests/join/as-account")
        .json(&JoinAsAccountRequest {
            token: token.clone(),
            password: None,
        })
        .await;

    // then: neither is let in, the link not being there for them
    as_a_guest.assert_status(StatusCode::NOT_FOUND);
    as_tomas.assert_status(StatusCode::NOT_FOUND);

    // when: marta joins through it as herself
    guests
        .as_("account_marta")
        .post("/guests/join/as-account")
        .json(&JoinAsAccountRequest {
            token,
            password: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;

    // then: she alone joined the weft, through a link made for her account
    let joined = guests
        .as_("account_ada")
        .get("/guests?subject=reading_copy:copy_weft")
        .await
        .json::<Vec<JoinedGuestDTO>>();
    assert_eq!(
        joined
            .iter()
            .map(|guest| (guest.name.clone(), guest.through.clone()))
            .collect::<Vec<_>>(),
        [(Some("Marta Weiss".to_owned()), ThroughDTO::Account)]
    );
}

/// The known guest of that name as ada finds them around the copy.
async fn standing_around(guests: &Guests, copy: &str, name: &str) -> KnownGuestDTO {
    known_around(guests, "account_ada", copy)
        .await
        .into_iter()
        .find(|known| known.name.as_deref() == Some(name))
        .expect("the known guest is listed")
}

/// The links to the copy as ada finds them listed.
async fn links_on_as_listed(guests: &Guests, copy: &str) -> Vec<GuestInvitationDTO> {
    guests
        .as_("account_ada")
        .get(&format!("/guests/invitations?subject=reading_copy:{copy}"))
        .await
        .json::<Vec<GuestInvitationDTO>>()
}

#[tokio::test]
async fn a_guest_joining_a_project_knowing_as_many_guests_as_it_may_joins_but_is_not_known() {
    // given: the loom project knowing as many guests as a project may know
    let guests = guests().await;
    let project = guests_core::ProjectLink::from("project_loom");
    let mut transaction =
        transactions::Transactions::begin(&transactions::InMemoryTransactions::new())
            .await
            .expect("a transaction begins");
    for each in 0..guests_core::GUESTS_PER_PROJECT.most() {
        let who = guests_core::KnownAs::Address(
            email::EmailAddress::new(&format!("reader{each}@example.com")).expect("an address"),
        );
        guests_core::KnownProjectGuestCatalog::remember(
            &*guests.known,
            &mut transaction,
            &guests_core::KnownProjectGuestSummary {
                id: guests_core::KnownProjectGuestId::of(&project, &who),
                version: eventsourcing::Version::of(1),
                project: project.clone(),
                who,
                name: None,
                subjects: vec![guests_core::Subject::ReadingCopy(
                    guests_core::ReadingCopyLink::from("copy_loom"),
                )],
                invited_address: None,
                with_guests: true,
                reachable: true,
                last_contacted_at: guests.clock.now(),
            },
        )
        .await
        .expect("remembering should succeed");
    }
    transaction.finish().await.expect("the transaction commits");
    let link = a_link_for(&guests, "copy_loom", "priya@example.com").await;

    // when: priya joins through her link
    joins(
        &guests,
        &link,
        "Priya",
        Some("priya@example.com"),
        &[purpose::INVITE_AGAIN],
    )
    .await;

    // then: she joined, yet the project does not know her
    let known = guests_core::KnownProjectGuestCatalog::reachable_in(&*guests.known, &project)
        .await
        .expect("listing should succeed");
    assert_eq!(
        known.len(),
        guests_core::GUESTS_PER_PROJECT.most(),
        "a project knowing as many guests as it may knows no more"
    );
}
