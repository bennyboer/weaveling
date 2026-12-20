use axum::http::StatusCode;
use axum_test::TestResponse;
use futures_util::future;
use guests_contract::{
    GuestInvitationDTO, InvitedToDTO, JoinAsAccountRequest, JoinAsGuestRequest, JoinedDTO,
    JoinedGuestDTO, JoinedSubjectDTO, MakeGuestInvitationsRequest, SubjectDTO, refused,
};
use guests_core::{ProjectLink, ReadingCopyLink, Subject};
use serde_json::Value;

use crate::support::{
    Guests, INVITED_TO, IssuingAnswer, NOW, SERVED_AT, an_invitation, an_invitation_for, extended,
    following_link, guest_session_set, guests, named, refusal, signed_up,
};

/// The guests feature having heard of the loom's name, and the token of a link ada made to the loom as asked.
async fn a_link(asked: MakeGuestInvitationsRequest) -> (Guests, String) {
    let guests = guests().await;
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

/// Someone signed out joining through a link under a name, without an address, with the password given.
async fn joins(guests: &Guests, token: &str, name: &str, password: Option<&str>) -> TestResponse {
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: token.to_owned(),
            name: name.to_owned(),
            email: None,
            password: password.map(str::to_owned),
            consents: Vec::new(),
            language: None,
        })
        .await
}

/// An account signed in joining through a link as itself, with the password given.
async fn joins_as(
    guests: &Guests,
    account: &str,
    token: &str,
    password: Option<&str>,
) -> TestResponse {
    guests
        .as_(account)
        .post("/guests/join/as-account")
        .json(&JoinAsAccountRequest {
            token: token.to_owned(),
            password: password.map(str::to_owned),
        })
        .await
}

/// How many joined through the loom's links, as its list tells it once told.
async fn joined_on_the_loom(guests: &Guests) -> Vec<u32> {
    guests.settle().await;

    guests
        .as_("account_ada")
        .get("/guests/invitations?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<GuestInvitationDTO>>()
        .iter()
        .map(|invitation| invitation.joined)
        .collect()
}

#[tokio::test]
async fn someone_joins_through_a_link_as_a_guest_and_is_told_their_own_link_once() {
    // given: a link ada made to the loom
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;

    // when: priya joins through it under her name, leaving her address
    let joined = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: token.clone(),
            name: "  Priya ".to_owned(),
            email: Some("priya@example.org".to_owned()),
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await;

    // then: she joined the loom, a session begun on this device, held in a cookie scripts cannot read
    joined.assert_status(StatusCode::CREATED);
    let session = guest_session_set(&joined).expect("joining begins a session");
    assert!(session.contains("; HttpOnly; Secure; SameSite=Strict; Path=/;"));
    let joined = joined.json::<JoinedDTO>();
    // and: she is told her own link, which is no other link's, and not her session's
    assert_eq!(
        joined.subject,
        SubjectDTO::ReadingCopy("copy_loom".to_owned())
    );
    assert_eq!(joined.subject_name, "Chapters 1–3");
    let own = joined
        .personal_link
        .expect("a guest is told their own link");
    assert_eq!(own.len(), 48);
    assert_ne!(own, token);
    assert!(!session.contains(&own));
    // and: it was mailed to her as well, leading to where the instance is served
    assert!(joined.mailed);
    let mailed = guests.mailbox.sent_to("priya@example.org");
    assert_eq!(mailed.len(), 1);
    assert!(mailed[0].body.contains(&format!("{SERVED_AT}/guest#{own}")));
    assert!(mailed[0].body.contains("“Chapters 1–3”"));
    // and: the link counts her
    assert_eq!(joined_on_the_loom(&guests).await, [1]);
}

#[tokio::test]
async fn someone_joining_without_an_address_is_mailed_nothing() {
    // given: a link ada made to the loom
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;

    // when: jonas joins through it, leaving no address
    let joined = joins(&guests, &token, "Jonas", None).await;

    // then: he is told his own link, and it is not said to be mailed
    joined.assert_status(StatusCode::CREATED);
    let joined = joined.json::<JoinedDTO>();
    assert!(joined.personal_link.is_some());
    assert!(!joined.mailed);
}

#[tokio::test]
async fn a_link_lets_no_more_join_than_it_was_made_for() {
    // given: a link for one
    let (guests, token) = a_link(an_invitation_for("copy_loom", "For Lena", 1)).await;

    // when: lena joins, then jonas tries
    joins(&guests, &token, "Lena", None)
        .await
        .assert_status(StatusCode::CREATED);
    let jonas = joins(&guests, &token, "Jonas", None).await;

    // then: jonas is told it is full, and it counts lena alone
    jonas.assert_status(StatusCode::CONFLICT);
    assert_eq!(refusal(&jonas), refused::INVITATION_FULL);
    assert_eq!(joined_on_the_loom(&guests).await, [1]);
    // and: whoever follows it is told it is full
    assert_eq!(
        guests
            .anyone()
            .post(INVITED_TO)
            .json(&following_link(&token))
            .await
            .json::<InvitedToDTO>(),
        InvitedToDTO::Full
    );
}

#[tokio::test]
async fn a_link_asking_a_password_lets_in_only_whoever_gives_it_and_holds_back_too_many_wrong_tries()
 {
    // given: a link asking a password
    let (guests, token) = a_link(MakeGuestInvitationsRequest {
        password: Some("weft".to_owned()),
        ..an_invitation("copy_loom", "Writing group")
    })
    .await;

    // when: one joins with none, one with a wrong one, and one with the right one
    let without = joins(&guests, &token, "Jonas", None).await;
    let wrong = joins(&guests, &token, "Jonas", Some("warp")).await;
    let right = joins(&guests, &token, "Priya", Some("weft")).await;

    // then: only the right one is let in, which forgives the wrong ones before it
    for refused_one in [&without, &wrong] {
        refused_one.assert_status(StatusCode::FORBIDDEN);
        assert_eq!(refusal(refused_one), refused::PASSWORD_WRONG);
    }
    right.assert_status(StatusCode::CREATED);

    // when: wrong passwords are tried until they are held back
    for _ in 0..guests_core::PASSWORD_TRIES.free {
        joins(&guests, &token, "Mallory", Some("guess"))
            .await
            .assert_status(StatusCode::FORBIDDEN);
    }
    let held_back = joins(&guests, &token, "Mallory", Some("weft")).await;

    // then: even the right one waits, told for how long
    held_back.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refusal(&held_back), refused::TRIES_HELD_BACK);
    assert!(held_back.json::<Value>()["minutes"].as_u64() >= Some(1));

    // when: the wait is over
    guests.clock.set(clock::at(NOW + 60 * 60));

    // then: the right one is let in again
    joins(&guests, &token, "Lena", Some("weft"))
        .await
        .assert_status(StatusCode::CREATED);
    assert_eq!(joined_on_the_loom(&guests).await, [2]);
}

#[tokio::test]
async fn wrong_passwords_tried_at_once_get_no_more_guesses_than_tried_one_by_one() {
    // given: a link asking a password
    let (guests, token) = a_link(MakeGuestInvitationsRequest {
        password: Some("weft".to_owned()),
        ..an_invitation("copy_loom", "Writing group")
    })
    .await;

    // when: twice as many wrong passwords as are forgiven are tried all at once
    let tries = 2 * guests_core::PASSWORD_TRIES.free;
    let answers =
        future::join_all((0..tries).map(|_| joins(&guests, &token, "Mallory", Some("guess"))))
            .await;

    // then: no more are checked than are forgiven, and the rest are held back
    let checked = answers
        .iter()
        .filter(|answer| refusal(answer) == refused::PASSWORD_WRONG)
        .count();
    let held_back = answers
        .iter()
        .filter(|answer| refusal(answer) == refused::TRIES_HELD_BACK)
        .count();
    assert_eq!(
        (checked, held_back),
        (5, 5),
        "each try is counted before its password is checked, so tries sent together cannot all pass a count none of them made yet"
    );
}

#[tokio::test]
async fn a_name_or_an_address_that_will_not_do_lets_nobody_in() {
    // given: a link to the loom
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;
    let joining = |name: &str, email: Option<&str>| JoinAsGuestRequest {
        token: token.clone(),
        name: name.to_owned(),
        email: email.map(str::to_owned),
        password: None,
        consents: Vec::new(),
        language: None,
    };

    // when: someone joins blank, broken, too long, or with no address
    for (asked, kind) in [
        (joining(" ", None), refused::NAME_BLANK),
        (joining("Pri\nya", None), refused::NAME_CONTROL_CHARACTER),
        (joining(&"a".repeat(81), None), refused::NAME_TOO_LONG),
        (joining("Priya", Some("priya")), refused::EMAIL_INVALID),
    ] {
        let refused_one = guests.anyone().post("/guests/join").json(&asked).await;

        // then: each is refused for what it is
        refused_one.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(refusal(&refused_one), kind);
    }
    // and: an address left blank is no address
    guests
        .anyone()
        .post("/guests/join")
        .json(&joining("Priya", Some(" ")))
        .await
        .assert_status(StatusCode::CREATED);
    assert_eq!(joined_on_the_loom(&guests).await, [1]);
}

#[tokio::test]
async fn nobody_joins_a_copy_closed_since_or_a_link_withdrawn() {
    // given: a link to the loom, and one to the loom withdrawn
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;
    let ada = guests.as_("account_ada");
    let withdrawn = ada
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "For Lena"))
        .await
        .issued();
    ada.post(&format!("/guests/invitations/{}/withdrawn", withdrawn.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // when: someone joins through the withdrawn one
    let through_withdrawn = joins(
        &guests,
        withdrawn.token.as_deref().expect("a link made has a token"),
        "Priya",
        None,
    )
    .await;

    // then: it leads nowhere
    through_withdrawn.assert_status(StatusCode::NOT_FOUND);

    // when: the loom closed an hour ago, and someone joins through the other
    extended(&guests.core, "copy_loom", clock::at(NOW - 60 * 60), 3).await;
    let closed = joins(&guests, &token, "Priya", None).await;

    // then: it is closed
    closed.assert_status(StatusCode::CONFLICT);
    assert_eq!(refusal(&closed), refused::SUBJECT_CLOSED);
}

#[tokio::test]
async fn an_account_outside_the_project_joins_as_itself_once_however_often_it_asks() {
    // given: a link ada made to the loom
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;

    // when: marta, an account outside the project, joins through it as herself
    let joined = joins_as(&guests, "account_marta", &token, None).await;

    // then: she joined the loom, with no link of her own nor a guest's session, as she comes back signed in
    joined.assert_status(StatusCode::CREATED);
    assert_eq!(guest_session_set(&joined), None);
    assert_eq!(
        joined.json::<JoinedDTO>(),
        JoinedDTO {
            subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            personal_link: None,
            mailed: false,
        }
    );
    // and: the link counts her
    assert_eq!(joined_on_the_loom(&guests).await, [1]);

    // when: she joins again, through it and through another link to the loom
    let other = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Book club"))
        .await
        .issued()
        .token
        .expect("a link made has a token");
    guests.settle().await;
    for through in [&token, &other] {
        joins_as(&guests, "account_marta", through, None)
            .await
            .assert_status(StatusCode::CREATED);
    }

    // then: it changes nothing, as she joined the loom already
    let mut counted = joined_on_the_loom(&guests).await;
    counted.sort_unstable();
    assert_eq!(counted, [0, 1]);
}

#[tokio::test]
async fn an_account_joins_only_while_the_link_lets_it_and_with_the_password_it_asks() {
    // given: a link for one, asking a password, which lena filled already
    let (guests, token) = a_link(MakeGuestInvitationsRequest {
        password: Some("weft".to_owned()),
        ..an_invitation_for("copy_loom", "For Lena", 1)
    })
    .await;

    // when: marta joins as herself, with no password and with a wrong one
    let without = joins_as(&guests, "account_marta", &token, None).await;
    let wrong = joins_as(&guests, "account_marta", &token, Some("warp")).await;

    // then: neither lets her in
    for refused_one in [&without, &wrong] {
        refused_one.assert_status(StatusCode::FORBIDDEN);
        assert_eq!(refusal(refused_one), refused::PASSWORD_WRONG);
    }

    // when: lena joins, then marta gives the right one
    joins(&guests, &token, "Lena", Some("weft"))
        .await
        .assert_status(StatusCode::CREATED);
    let full = joins_as(&guests, "account_marta", &token, Some("weft")).await;

    // then: marta is told it is full, and it counts lena alone
    full.assert_status(StatusCode::CONFLICT);
    assert_eq!(refusal(&full), refused::INVITATION_FULL);
    assert_eq!(joined_on_the_loom(&guests).await, [1]);
}

#[tokio::test]
async fn a_member_of_the_project_following_a_link_is_sent_to_the_copy_and_joins_nothing() {
    // given: a link for one to the loom
    let (guests, token) = a_link(an_invitation_for("copy_loom", "For Lena", 1)).await;

    // when: bea, a reader of the project, follows it, and joins as herself
    let invited = guests
        .as_("account_bea")
        .post(INVITED_TO)
        .json(&following_link(&token))
        .await;
    let joined = joins_as(&guests, "account_bea", &token, None).await;

    // then: she is told she reads the copy in her project
    assert_eq!(
        invited.json::<InvitedToDTO>(),
        InvitedToDTO::AlreadyMember {
            project: "project_loom".to_owned(),
            subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
        }
    );
    // and: joining is refused, as there is nothing to join
    joined.assert_status(StatusCode::CONFLICT);
    assert_eq!(refusal(&joined), refused::ALREADY_MEMBER);
    // and: the link counts nobody, so lena still joins
    assert_eq!(joined_on_the_loom(&guests).await, [0]);
    joins(&guests, &token, "Lena", None)
        .await
        .assert_status(StatusCode::CREATED);

    // when: bea follows it again, now that it is full
    let full = guests
        .as_("account_bea")
        .post(INVITED_TO)
        .json(&following_link(&token))
        .await;

    // then: she is still sent to the copy in her project, as the link was never to keep her out
    assert!(matches!(
        full.json::<InvitedToDTO>(),
        InvitedToDTO::AlreadyMember { .. }
    ));
}

/// What an account joined, as it asks for it.
async fn joined_by(guests: &Guests, account: &str) -> Vec<JoinedSubjectDTO> {
    let asked = guests.as_(account).get("/guests/joined").await;
    asked.assert_status_ok();

    asked.json::<Vec<JoinedSubjectDTO>>()
}

#[tokio::test]
async fn what_an_account_joined_is_shared_with_it_until_it_is_deleted_closed_or_not() {
    // given: a link ada made to the loom, which marta joined as herself
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;
    signed_up(&guests.core, "account_ada", "Ada Lovelace").await;
    guests
        .core
        .remember_project_name(None, &ProjectLink::from("project_loom"), "The Loom", 1)
        .await
        .expect("hearing a project's name should succeed");
    joins_as(&guests, "account_marta", &token, None)
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;

    // then: she finds the loom's copy shared with her, of the loom, by ada, open without end, as joined now
    assert_eq!(
        joined_by(&guests, "account_marta").await,
        vec![JoinedSubjectDTO {
            subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            work_name: Some("The Loom".to_owned()),
            shared_by: Some("Ada Lovelace".to_owned()),
            open_until: None,
            joined_at: clock::text::serialize(clock::at(NOW)),
        }]
    );
    // and: nobody else finds it shared with them
    assert_eq!(joined_by(&guests, "account_otto").await, vec![]);

    // when: the loom is renamed, and its copy closes for feedback
    guests
        .core
        .remember_project_name(
            None,
            &ProjectLink::from("project_loom"),
            "The Great Loom",
            2,
        )
        .await
        .expect("hearing a project's name should succeed");
    extended(&guests.core, "copy_loom", clock::at(NOW - 60), 3).await;

    // then: it stays, by the work's new name, telling since when it is closed
    assert_eq!(
        joined_by(&guests, "account_marta")
            .await
            .iter()
            .map(|joined| (joined.work_name.clone(), joined.open_until.clone()))
            .collect::<Vec<_>>(),
        vec![(
            Some("The Great Loom".to_owned()),
            Some(clock::text::serialize(clock::at(NOW - 60)))
        )]
    );

    // when: the loom is deleted
    guests
        .core
        .forget_subject(
            None,
            &Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            clock::at(NOW),
        )
        .await
        .expect("hearing a copy gone should succeed");

    // then: it is shared with her no more
    assert_eq!(joined_by(&guests, "account_marta").await, vec![]);
}

#[tokio::test]
async fn what_a_guest_without_an_account_joined_is_listed_for_no_account() {
    // given: priya joined the loom without an account
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;
    joins(&guests, &token, "Priya", None)
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;

    // expect: no account finds it shared with them, nor is it asked for without one
    assert_eq!(joined_by(&guests, "account_ada").await, vec![]);
    guests
        .anyone()
        .get("/guests/joined")
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
}

/// Who joined the loom, as an account asks for it.
async fn who_joined_the_loom(guests: &Guests, account: &str) -> TestResponse {
    guests.settle().await;

    guests
        .as_(account)
        .get("/guests?subject=reading_copy:copy_loom")
        .await
}

#[tokio::test]
async fn the_authors_find_who_joined_a_copy_the_first_to_join_first_and_how_each_is_reached() {
    // given: a link ada made to the loom, which jonas joined without an address, priya with one,
    // and marta as herself
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;
    signed_up(&guests.core, "account_marta", "Marta Weiss").await;
    joins(&guests, &token, "Jonas", None)
        .await
        .assert_status(StatusCode::CREATED);
    guests.clock.set(clock::at(NOW + 60));
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: token.clone(),
            name: "Priya".to_owned(),
            email: Some("priya@example.org".to_owned()),
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.clock.set(clock::at(NOW + 120));
    joins_as(&guests, "account_marta", &token, None)
        .await
        .assert_status(StatusCode::CREATED);

    // when: otto, an author, asks who joined the loom
    let asked = who_joined_the_loom(&guests, "account_otto").await;

    // then: all three are found in the order they joined, each by name, through the writing group's link
    asked.assert_status_ok();
    let found = asked.json::<Vec<JoinedGuestDTO>>();
    assert_eq!(
        found
            .iter()
            .map(|joined| (
                joined.name.as_deref(),
                joined.with_account,
                joined.left_email,
                joined.through.named(),
                joined.shut_out_at.is_some(),
            ))
            .collect::<Vec<_>>(),
        vec![
            (Some("Jonas"), false, false, "Writing group", false),
            (Some("Priya"), false, true, "Writing group", false),
            (Some("Marta Weiss"), true, false, "Writing group", false),
        ]
    );
    assert_eq!(
        found
            .iter()
            .map(|joined| joined.joined_at.clone())
            .collect::<Vec<_>>(),
        [NOW, NOW + 60, NOW + 120]
            .map(|at| clock::text::serialize(clock::at(at)))
            .to_vec()
    );
    // and: no address is told, nor anyone's token
    let told = asked.text();
    assert!(!told.contains("priya@example.org"));
    assert!(!told.contains("token"));
}

#[tokio::test]
async fn who_joined_is_for_the_owners_and_authors_alone() {
    // given: a link ada made to the loom, which priya joined
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;
    joins(&guests, &token, "Priya", None)
        .await
        .assert_status(StatusCode::CREATED);

    // when: bea, a reader of the project, and marta, outside it, ask who joined
    let by_a_reader = who_joined_the_loom(&guests, "account_bea").await;
    let from_outside = who_joined_the_loom(&guests, "account_marta").await;

    // then: the reader is told it is for the authors, and to marta the copy is not there
    by_a_reader.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(refusal(&by_a_reader), refused::INVITATIONS_FOR_AUTHORS);
    from_outside.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_account_shut_out_does_not_join_again() {
    // given: a link ada made to the loom, which marta joined as herself, and was shut out of
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;
    joins_as(&guests, "account_marta", &token, None)
        .await
        .assert_status(StatusCode::CREATED);
    let marta = who_joined_the_loom(&guests, "account_otto")
        .await
        .json::<Vec<JoinedGuestDTO>>()[0]
        .guest
        .clone();
    guests
        .as_("account_otto")
        .put(&format!("/guests/{marta}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // when: she joins again through the link
    let again = joins_as(&guests, "account_marta", &token, None).await;

    // then: she is told she was shut out
    again.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(refusal(&again), refused::SHUT_OUT);
}

#[tokio::test]
async fn an_account_forgotten_with_the_link_it_joined_by_joins_the_same_copy_again_through_another()
{
    // given: marta, who joined the loom as herself through a link ada withdrew since
    let (guests, token) = a_link(an_invitation("copy_loom", "Writing group")).await;
    joins_as(&guests, "account_marta", &token, None)
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;
    let withdrawn = guests
        .as_("account_ada")
        .get("/guests/invitations?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<GuestInvitationDTO>>()[0]
        .id
        .clone();
    guests
        .as_("account_ada")
        .post(&format!("/guests/invitations/{withdrawn}/withdrawn"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // when: the link is deleted and forgotten long after, and marta with it
    guests
        .clock
        .set(clock::at(NOW) + guests_core::ENDED_KEPT_FOR + time::Duration::days(1));
    guests
        .core
        .delete_ended(100)
        .await
        .expect("deleting should succeed");
    guests.settle().await;
    guests
        .clock
        .set(clock::at(NOW) + guests_core::ENDED_KEPT_FOR * 2 + time::Duration::days(2));
    guests
        .core
        .forget_deleted(100)
        .await
        .expect("forgetting should succeed");
    guests.settle().await;

    // then: the loom is shared with her no more
    assert!(joined_by(&guests, "account_marta").await.is_empty());

    // when: ada makes another link to the loom, and marta joins through it
    let another = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Second round"))
        .await
        .issued()
        .token
        .expect("a link made has a token");
    guests.settle().await;
    joins_as(&guests, "account_marta", &another, None)
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;

    // then: the loom is shared with her again, as she joined after she was forgotten
    let joined = joined_by(&guests, "account_marta").await;
    assert_eq!(joined.len(), 1);
    assert_eq!(
        joined[0].subject,
        SubjectDTO::ReadingCopy("copy_loom".to_owned())
    );
}
