use axum::http::StatusCode;
use axum::http::header::COOKIE;
use guests_contract::{
    GuestInvitationDTO, JoinAsGuestRequest, MakeGuestInvitationsRequest, MeantDTO, refused,
};

use crate::support::{
    IssuingAnswer, NOW, an_invitation, an_invitation_for, guest_session_set, guests, refusal,
};

fn listed_on(response: axum_test::TestResponse) -> Vec<(String, bool)> {
    response
        .json::<Vec<GuestInvitationDTO>>()
        .into_iter()
        .map(|link| (link.meant.named().to_owned(), link.token.is_some()))
        .collect()
}

#[tokio::test]
async fn an_owner_and_an_author_issue_invitations_listed_newest_first_and_withdrawn_ones_last() {
    // given: ada, an owner, and otto, an author of the loom project
    let guests = guests().await;
    let (ada, otto) = (guests.as_("account_ada"), guests.as_("account_otto"));

    // when: ada makes an invitation for Lena, and otto one for the writing group, for eight
    let for_lena = ada
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "  For Lena "))
        .await;
    let group = otto
        .post("/guests/invitations")
        .json(&an_invitation_for("copy_loom", "Writing group", 8))
        .await;

    // then: each is made as asked, its token drawn, nobody joined yet
    for_lena.assert_status(StatusCode::CREATED);
    group.assert_status(StatusCode::CREATED);
    let made = group.issued();
    assert_eq!(
        made.meant,
        MeantDTO::Anyone {
            purpose: "Writing group".to_owned(),
            at_most: Some(8)
        }
    );
    assert_eq!(made.joined, 0);
    assert!(!made.asks_password);
    assert_eq!(made.issued_at, clock::text::serialize(clock::at(NOW)));
    assert_eq!(made.token.as_deref().map(str::len), Some(48));
    assert_eq!(for_lena.issued().meant.named(), "For Lena");

    // when: the link for Lena is withdrawn, twice
    let lena = for_lena.issued().id;
    for _ in 0..2 {
        ada.post(&format!("/guests/invitations/{lena}/withdrawn"))
            .await
            .assert_status(StatusCode::NO_CONTENT);
    }

    // then: the copy's invitations are listed, once told, the working one first, the withdrawn one last without its token
    guests.settle().await;
    let listed = otto
        .get("/guests/invitations?subject=reading_copy:copy_loom")
        .await;
    listed.assert_status_ok();
    let listed = listed.json::<Vec<GuestInvitationDTO>>();
    assert_eq!(
        listed
            .iter()
            .map(|link| (
                link.meant.named(),
                link.token.is_some(),
                link.withdrawn_at.is_some()
            ))
            .collect::<Vec<_>>(),
        [("Writing group", true, false), ("For Lena", false, true)]
    );
}

#[tokio::test]
async fn a_password_is_asked_for_but_never_told_back() {
    // given: the loom project's guests
    let guests = guests().await;
    let ada = guests.as_("account_ada");

    // when: an invitation asking a password is made
    let made = ada
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            password: Some("weft".to_owned()),
            ..an_invitation("copy_loom", "Beta readers")
        })
        .await;

    // then: it asks a password, which is told back nowhere
    made.assert_status(StatusCode::CREATED);
    assert!(made.issued().asks_password);
    assert!(!made.text().contains("weft"));
    guests.settle().await;
    let listed = ada
        .get("/guests/invitations?subject=reading_copy:copy_loom")
        .await;
    assert!(!listed.text().contains("weft"));
}

#[tokio::test]
async fn a_reader_is_told_invitations_are_for_authors_and_an_outsider_finds_nothing() {
    // given: bea, a reader of the loom project, and otto, no member of the shuttle project
    let guests = guests().await;
    let (bea, otto) = (guests.as_("account_bea"), guests.as_("account_otto"));
    let ada = guests.as_("account_ada");
    let shuttle = ada
        .post("/guests/invitations")
        .json(&an_invitation("copy_shuttle", "Elsewhere"))
        .await
        .issued()
        .id;

    // when: bea lists, issues and withdraws invitations in the loom project
    let refused_to_bea = [
        bea.get("/guests/invitations?subject=reading_copy:copy_loom")
            .await,
        bea.post("/guests/invitations")
            .json(&an_invitation("copy_loom", "Mine"))
            .await,
    ];
    // then: she is told invitations are for authors
    for response in refused_to_bea {
        response.assert_status(StatusCode::FORBIDDEN);
        assert_eq!(refusal(&response), refused::INVITATIONS_FOR_AUTHORS);
    }

    // when: otto lists and issues invitations on the shuttle, withdraws one there, and asks of a copy never heard of
    let unknown_to_otto = [
        otto.get("/guests/invitations?subject=reading_copy:copy_shuttle")
            .await,
        otto.post("/guests/invitations")
            .json(&an_invitation("copy_shuttle", "Mine"))
            .await,
        otto.post(&format!("/guests/invitations/{shuttle}/withdrawn"))
            .await,
        otto.get("/guests/invitations?subject=reading_copy:copy_nowhere")
            .await,
        otto.post("/guests/invitations/guest_invitation_nonsense/withdrawn")
            .await,
    ];
    // then: there is nothing there for him
    for response in unknown_to_otto {
        response.assert_status(StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn an_invitation_is_refused_for_a_closed_copy_and_when_it_says_nothing_or_lets_nobody_in() {
    // given: ada, owner of the loom project
    let guests = guests().await;
    let ada = guests.as_("account_ada");

    // when: invitations are asked for that cannot be issued
    for (asked, status, kind) in [
        (
            an_invitation("copy_closed", "Too late"),
            StatusCode::CONFLICT,
            refused::SUBJECT_CLOSED,
        ),
        (
            an_invitation("copy_loom", "   "),
            StatusCode::BAD_REQUEST,
            refused::PURPOSE_BLANK,
        ),
        (
            an_invitation("copy_loom", "Beta\nreaders"),
            StatusCode::BAD_REQUEST,
            refused::PURPOSE_CONTROL_CHARACTER,
        ),
        (
            an_invitation("copy_loom", &"a".repeat(121)),
            StatusCode::BAD_REQUEST,
            refused::PURPOSE_TOO_LONG,
        ),
        (
            an_invitation_for("copy_loom", "Nobody", 0),
            StatusCode::BAD_REQUEST,
            refused::NOBODY_MAY_JOIN,
        ),
        (
            MakeGuestInvitationsRequest {
                password: Some("  ".to_owned()),
                ..an_invitation("copy_loom", "Blank password")
            },
            StatusCode::BAD_REQUEST,
            refused::PASSWORD_BLANK,
        ),
    ] {
        let response = ada.post("/guests/invitations").json(&asked).await;

        // then: each is refused for what it is
        response.assert_status(status);
        assert_eq!(refusal(&response), kind);
    }
    // and: none was issued
    let listed = ada
        .get("/guests/invitations?subject=reading_copy:copy_loom")
        .await;
    assert!(listed_on(listed).is_empty());
}

#[tokio::test]
async fn a_deleted_copy_takes_its_invitations_with_it() {
    // given: an invitation to the loom copy
    let guests = guests().await;
    let ada = guests.as_("account_ada");
    let made = ada
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "For Lena"))
        .await
        .issued()
        .id;

    guests.settle().await;

    // when: the copy is deleted
    guests
        .core
        .forget_subject(
            None,
            &guests_core::Subject::ReadingCopy(guests_core::ReadingCopyLink::from("copy_loom")),
            clock::at(NOW),
        )
        .await
        .expect("forgetting a copy should succeed");
    guests.settle().await;

    // then: its invitations are not there, deleted, nor is the copy
    ada.get("/guests/invitations?subject=reading_copy:copy_loom")
        .await
        .assert_status(StatusCode::NOT_FOUND);
    ada.post(&format!("/guests/invitations/{made}/withdrawn"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    // and: a late message of the copy does not bring it back
    crate::support::heard_of(&guests.core, "copy_loom", "project_loom", None).await;
    ada.get("/guests/invitations?subject=reading_copy:copy_loom")
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_invitation_deleted_with_its_copy_is_forgotten_whole_once_deleted_long_enough_ago() {
    // given: an invitation to the loom copy, priya joined through it and signed in, the copy then deleted
    let guests = guests().await;
    let token = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "For Lena"))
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
    let session = guest_session_set(&joined)
        .expect("joining begins a session")
        .split(';')
        .next()
        .expect("a cookie set has a name and a value")
        .to_owned();
    guests.settle().await;
    let signed_in = |guests: &crate::support::Guests| {
        guests
            .anyone()
            .get("/guests/sessions/current")
            .add_header(COOKIE, session.clone())
    };
    guests
        .core
        .forget_subject(
            None,
            &guests_core::Subject::ReadingCopy(guests_core::ReadingCopyLink::from("copy_loom")),
            clock::at(NOW),
        )
        .await
        .expect("deleting a copy's invitations should succeed");
    guests.settle().await;
    // and: priya reading on every few days meanwhile
    for day in (5..=25).step_by(5) {
        guests.clock.set(clock::at(NOW) + time::Duration::days(day));
        signed_in(&guests).await.assert_status_ok();
    }

    // when: the chore runs a day before the time it is kept for is up
    guests
        .clock
        .set(clock::at(NOW) + guests_core::DELETED_KEPT_FOR - time::Duration::days(1));
    let early = guests
        .core
        .forget_deleted(100)
        .await
        .expect("forgetting should succeed");
    // then: nothing is forgotten yet, and priya is still signed in
    assert_eq!(early, 0);
    signed_in(&guests).await.assert_status_ok();

    // when: it runs once the time is up, and again
    guests
        .clock
        .set(clock::at(NOW) + guests_core::DELETED_KEPT_FOR + time::Duration::days(1));
    let due = guests
        .core
        .forget_deleted(100)
        .await
        .expect("forgetting should succeed");
    let again = guests
        .core
        .forget_deleted(100)
        .await
        .expect("forgetting should succeed");

    // then: the invitation is forgotten, once
    assert_eq!((due, again), (1, 0));
    // and: priya with it, so her session lets nobody act any more
    guests.settle().await;
    signed_in(&guests)
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn an_invitation_withdrawn_or_to_a_copy_that_closed_is_deleted_once_it_ended_long_enough_ago()
{
    // given: two invitations to the loom copy, one of them withdrawn, and one to a copy that closes in a day
    let guests = guests().await;
    crate::support::heard_of(
        &guests.core,
        "copy_closing",
        "project_loom",
        Some(clock::at(NOW + 24 * 60 * 60)),
    )
    .await;
    let ada = guests.as_("account_ada");
    let mut issued = Vec::new();
    for (copy, purpose) in [
        ("copy_loom", "For Lena"),
        ("copy_loom", "Writing group"),
        ("copy_closing", "Last look"),
    ] {
        issued.push(
            ada.post("/guests/invitations")
                .json(&an_invitation(copy, purpose))
                .await
                .issued()
                .id,
        );
    }
    ada.post(&format!("/guests/invitations/{}/withdrawn", issued[0]))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // when: the chore runs an hour before thirty days have passed since the copy closed
    guests.clock.set(
        clock::at(NOW + 24 * 60 * 60) + guests_core::ENDED_KEPT_FOR - time::Duration::hours(1),
    );
    let early = guests
        .core
        .delete_ended(100)
        .await
        .expect("deleting should succeed");
    // then: it deletes only the one withdrawn more than thirty days ago
    assert_eq!(early, 1);
    guests.settle().await;
    let listed = |copy: &'static str| {
        let ada = guests.as_("account_ada");
        async move {
            ada.get(&format!("/guests/invitations?subject=reading_copy:{copy}"))
                .await
                .json::<Vec<GuestInvitationDTO>>()
                .into_iter()
                .map(|invitation| invitation.meant.named().to_owned())
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(listed("copy_loom").await, ["Writing group"]);
    assert_eq!(listed("copy_closing").await, ["Last look"]);

    // when: it runs once thirty days have passed since the copy closed
    guests
        .clock
        .set(clock::at(NOW + 24 * 60 * 60) + guests_core::ENDED_KEPT_FOR + time::Duration::days(1));
    let due = guests
        .core
        .delete_ended(100)
        .await
        .expect("deleting should succeed");

    // then: the invitation to the closed copy is deleted too, and the one still working stays
    assert_eq!(due, 1);
    guests.settle().await;
    assert!(listed("copy_closing").await.is_empty());
    assert_eq!(listed("copy_loom").await, ["Writing group"]);
}

#[tokio::test]
async fn an_invitation_to_a_copy_extended_in_time_stays_and_one_deleted_before_stays_deleted() {
    // given: an invitation to each of two copies that close in a day
    let guests = guests().await;
    let closes = clock::at(NOW + 24 * 60 * 60);
    for copy in ["copy_kept", "copy_late"] {
        crate::support::heard_of(&guests.core, copy, "project_loom", Some(closes)).await;
    }
    let ada = guests.as_("account_ada");
    for copy in ["copy_kept", "copy_late"] {
        ada.post("/guests/invitations")
            .json(&an_invitation(copy, "Last look"))
            .await
            .assert_status(StatusCode::CREATED);
    }
    guests.settle().await;
    let a_year_on = clock::at(NOW + 365 * 24 * 60 * 60);

    // when: one copy is extended within the thirty days after it closed
    guests.clock.set(closes + time::Duration::days(10));
    crate::support::extended(&guests.core, "copy_kept", a_year_on, 2).await;
    // and: the chore runs once thirty days have passed since both closed
    guests
        .clock
        .set(closes + guests_core::ENDED_KEPT_FOR + time::Duration::days(1));
    let deleted = guests
        .core
        .delete_ended(100)
        .await
        .expect("deleting should succeed");
    guests.settle().await;

    // then: only the invitation to the copy that stayed closed is deleted
    assert_eq!(deleted, 1);
    let listed = |copy: &'static str| {
        let ada = guests.as_("account_ada");
        async move {
            ada.get(&format!("/guests/invitations?subject=reading_copy:{copy}"))
                .await
                .json::<Vec<GuestInvitationDTO>>()
                .len()
        }
    };
    assert_eq!(
        (listed("copy_kept").await, listed("copy_late").await),
        (1, 0)
    );

    // when: the other copy is extended after its invitation was deleted
    crate::support::extended(&guests.core, "copy_late", a_year_on, 2).await;
    guests.settle().await;

    // then: its invitation stays deleted
    assert_eq!(listed("copy_late").await, 0);
}

#[tokio::test]
async fn the_password_of_a_link_may_be_as_long_as_the_limit_and_no_longer() {
    // given: ada, an owner of the loom project
    let guests = guests().await;
    let most = guests_core::InvitationPassword::MAX_CHARS;

    // when: she issues one link with a password exactly at the limit, and one a character past it
    let at_the_limit = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            password: Some("ä".repeat(most)),
            ..an_invitation("copy_loom", "Writing group")
        })
        .await;
    let past_it = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            password: Some("ä".repeat(most + 1)),
            ..an_invitation("copy_loom", "Writing group")
        })
        .await;

    // then: the one at the limit is issued
    at_the_limit.assert_status(StatusCode::CREATED);
    // and: the one past it is refused, told the limit and its length, counted in characters
    past_it.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(refusal(&past_it), refused::PASSWORD_TOO_LONG);
    let told = past_it.json::<serde_json::Value>();
    assert_eq!(
        (told["max"].as_u64(), told["actual"].as_u64()),
        (Some(256), Some(257))
    );
}

#[test]
fn the_client_is_told_the_same_most_people_at_once_the_core_holds_to() {
    // expect: the contract hands out the core's limit
    assert_eq!(
        guests_contract::MOST_PEOPLE_AT_ONCE,
        guests_core::MOST_PEOPLE_AT_ONCE
    );
}

#[tokio::test]
async fn a_link_letting_in_more_than_one_link_may_is_refused() {
    // given: the guests
    let guests = crate::support::guests().await;
    let most = guests_core::JOINING_BY_ONE_LINK.most() as u32;

    // when: ada makes a link letting one more in than a link may
    let response = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&crate::support::an_invitation_for(
            "copy_loom",
            "Everyone",
            most + 1,
        ))
        .await;

    // then: she is told how many one link may let in
    response.assert_status(StatusCode::CONFLICT);
    let problem = response.json::<serde_json::Value>();
    assert_eq!(problem["type"], guests_contract::refused::LIMIT_REACHED);
    assert_eq!(problem["most"], most);
    // and: a link letting in that many is made
    guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&crate::support::an_invitation_for(
            "copy_loom",
            "Everyone",
            most,
        ))
        .await
        .assert_status(StatusCode::CREATED);
}

#[tokio::test]
async fn a_copy_with_as_many_invitations_standing_as_it_may_have_is_told_there_is_no_room_for_another()
 {
    // given: as many links standing to the copy as it may have
    let guests = crate::support::guests().await;
    let ada = guests.as_("account_ada");
    let most = guests_core::OPEN_INVITATIONS_PER_SUBJECT.most();
    for each in 0..most {
        ada.post("/guests/invitations")
            .json(&crate::support::an_invitation(
                "copy_loom",
                &format!("Group {each}"),
            ))
            .await
            .assert_status(StatusCode::CREATED);
        if each % 50 == 0 {
            guests.settle().await;
        }
    }
    guests.settle().await;

    // when: ada makes one more
    let response = ada
        .post("/guests/invitations")
        .json(&crate::support::an_invitation("copy_loom", "One too many"))
        .await;

    // then: she is told there is no room for it
    response.assert_status(StatusCode::CONFLICT);
    let problem = response.json::<serde_json::Value>();
    assert_eq!(problem["type"], guests_contract::refused::LIMIT_REACHED);
    assert_eq!(problem["most"], most);
}
