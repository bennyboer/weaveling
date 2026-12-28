use axum::http::StatusCode;
use axum_test::TestResponse;
use guests_contract::{
    ForWhomDTO, GuestInvitationDTO, GuestsStatusResponse, InvitedToDTO, IssuedInvitationResponse,
    JoinAsGuestRequest, JoinedGuestDTO, MOST_PEOPLE_AT_ONCE, MakeGuestInvitationsRequest, MeantDTO,
    ThroughDTO, refused,
};

use guests_core::SharedAs;
use speech::Language;

use crate::support::{
    Guests, INVITED_TO, IssuingAnswer, NOW, an_invitation, extended, following_link, guests,
    guests_mailing_nobody, named, on, refusal,
};

#[tokio::test]
async fn guests_may_be_invited_by_email_only_where_the_instance_mails_them() {
    // given: one instance that mails guests, and one that mails nobody
    let (mailing, silent) = (guests().await, guests_mailing_nobody().await);

    // when: an owner asks each whether guests may be invited by email
    let by_mailing = mailing.as_("account_ada").get("/guests/status").await;
    let by_silent = silent.as_("account_ada").get("/guests/status").await;

    // then: only the one that mails says so
    by_mailing.assert_status_ok();
    assert_eq!(
        by_mailing.json::<GuestsStatusResponse>(),
        GuestsStatusResponse { mails: true }
    );
    assert_eq!(
        by_silent.json::<GuestsStatusResponse>(),
        GuestsStatusResponse { mails: false }
    );
}

#[tokio::test]
async fn a_link_to_pass_on_by_hand_is_issued_alone() {
    // given: ada, an owner of the loom project
    let guests = guests().await;

    // when: she makes a link for the writing group
    let made = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await;

    // then: one link is issued, for no address
    made.assert_status(StatusCode::CREATED);
    let told = made.json::<Vec<IssuedInvitationResponse>>();
    assert_eq!(told.len(), 1);
    assert!(matches!(made.issued().meant, MeantDTO::Anyone { .. }));
}

#[tokio::test]
async fn inviting_addresses_makes_a_link_for_each_that_one_person_joins_through() {
    // given: ada, an owner of the loom project
    let guests = guests().await;

    // when: she invites two addresses to the loom copy, asking a password
    let invited = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on("copy_loom"),
            password: Some("weft".to_owned()),
            for_whom: ForWhomDTO::People {
                emails: vec![
                    "lena@example.org".to_owned(),
                    "tomas@example.net".to_owned(),
                ],
                language: None,
                known: Vec::new(),
            },
        })
        .await;

    // then: each address has a link of its own, named for it, for one person, asking the password
    invited.assert_status(StatusCode::CREATED);
    let invited = invited.json::<Vec<IssuedInvitationResponse>>();
    let made: Vec<_> = invited
        .iter()
        .map(|made| {
            let link = &made.invitation;
            (link.meant.clone(), link.asks_password)
        })
        .collect();
    let for_address = |email: &str| MeantDTO::Address {
        email: email.to_owned(),
        known: false,
    };
    assert_eq!(
        made,
        [
            (for_address("lena@example.org"), true),
            (for_address("tomas@example.net"), true),
        ]
    );
    // and: guests mails none of them, as notifications tells whom they are for
    for email in ["lena@example.org", "tomas@example.net"] {
        assert!(guests.mailbox.sent_to(email).is_empty());
    }
}

#[tokio::test]
async fn an_instance_that_mails_nobody_issues_the_links_all_the_same() {
    // given: an instance that mails nobody
    let guests = guests_mailing_nobody().await;

    // when: ada invites lena
    let invited = invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await;

    // then: lena's link is issued
    invited.assert_status(StatusCode::CREATED);
    assert_eq!(invited.json::<Vec<IssuedInvitationResponse>>().len(), 1);
}

#[tokio::test]
async fn a_link_made_for_an_address_is_shared_again_while_its_person_has_not_joined() {
    // given: lena invited to the loom copy
    let guests = guests().await;
    let lena = links_of(&invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await);
    let (id, token) = (
        lena[0].0.clone(),
        lena[0].1.clone().expect("a link made has a token"),
    );

    // when: otto, an author, mails it again
    let again = guests
        .as_("account_otto")
        .post(&format!("/guests/invitations/{id}/mail"))
        .await;

    // then: it is shared again, and nothing more is answered
    again.assert_status(StatusCode::NO_CONTENT);
    assert_eq!(guests.shared_as(&id).await.len(), 2);

    // when: bea, a reader, tries the same
    let by_reader = guests
        .as_("account_bea")
        .post(&format!("/guests/invitations/{id}/mail"))
        .await;
    // then: she is refused
    assert_eq!(refusal(&by_reader), refused::INVITATIONS_FOR_AUTHORS);

    // when: lena joins, and her link is to be mailed again
    guests.settle().await;
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: "Lena".to_owned(),
            email: None,
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    let after_joining = guests
        .as_("account_ada")
        .post(&format!("/guests/invitations/{id}/mail"))
        .await;

    // then: it is refused, as nobody else may join through it
    assert_eq!(refusal(&after_joining), refused::INVITATION_FULL);
    assert_eq!(guests.shared_as(&id).await.len(), 2);
}

#[tokio::test]
async fn a_link_to_pass_on_by_hand_is_never_shared_again() {
    // given: a link for the writing group
    let guests = guests().await;
    let made = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .issued();

    // when: it is to be mailed
    let mailing = guests
        .as_("account_ada")
        .post(&format!("/guests/invitations/{}/mail", made.id))
        .await;

    // then: it is refused, as it was made for no address
    assert_eq!(refusal(&mailing), refused::NOT_FOR_AN_ADDRESS);
}

#[tokio::test]
async fn an_invitation_keeps_the_copy_as_it_was_named_and_open_when_it_was_issued() {
    // given: the loom's copy, named for the group and open for a day
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Draft for the group").await;
    extended(&guests.core, "copy_loom", clock::at(NOW + 86_400), 3).await;

    // when: ada invites lena to it by email
    let made = invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await;

    // then: the invitation keeps the copy's name and until when it is open
    assert_eq!(
        guests.shared_as(&made.issued().id).await,
        [SharedAs {
            name: "Draft for the group".to_owned(),
            open_until: Some(clock::at(NOW + 86_400)),
        }]
    );
}

#[tokio::test]
async fn a_link_shared_again_tells_the_copy_as_it_is_then() {
    // given: lena invited to the loom's copy, which is renamed since
    let guests = guests().await;
    let made = invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await;
    let id = made.issued().id;
    named(&guests.core, "copy_loom", "Draft, revised").await;

    // when: ada mails her link again, and invites lena again, who keeps her link
    guests
        .as_("account_ada")
        .post(&format!("/guests/invitations/{id}/mail"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;
    let again = invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await;

    // then: lena keeps her link
    assert_eq!(again.issued().id, id);
    // and: it was shared twice more, each time as the copy is named now
    let revised = SharedAs {
        name: "Draft, revised".to_owned(),
        open_until: None,
    };
    assert_eq!(guests.shared_as(&id).await[1..], [revised.clone(), revised]);
}

/// Ada inviting addresses to a copy, asking no password.
async fn invited_by_ada(guests: &Guests, copy: &str, emails: &[&str]) -> TestResponse {
    invited_by_ada_in(guests, copy, emails, None).await
}

/// Ada inviting addresses to a copy, asking no password, the mails to go out in a language.
async fn invited_by_ada_in(
    guests: &Guests,
    copy: &str,
    emails: &[&str],
    language: Option<&str>,
) -> TestResponse {
    guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on(copy),
            password: None,
            for_whom: ForWhomDTO::People {
                emails: emails.iter().map(|email| (*email).to_owned()).collect(),
                language: language.map(str::to_owned),
                known: Vec::new(),
            },
        })
        .await
}

#[tokio::test]
async fn an_invitation_keeps_the_language_it_was_made_in_when_shared_again() {
    // given: ada invited lena in German
    let guests = guests().await;
    let invited = invited_by_ada_in(&guests, "copy_loom", &["lena@example.org"], Some("de")).await;
    let (link, _) = links_of(&invited).remove(0);
    guests.settle().await;

    // when: she invites lena again, picking French
    invited_by_ada_in(&guests, "copy_loom", &["lena@example.org"], Some("fr"))
        .await
        .assert_status(StatusCode::CREATED);

    // then: the invitation was issued in German, and shared again in German
    assert_eq!(
        guests.languages_told(&link).await,
        [Some(Language::German), Some(Language::German)]
    );
}

#[tokio::test]
async fn an_invitation_asked_in_no_language_weaveling_speaks_goes_out_in_english() {
    // given: ada inviting lena, asking for Italian
    let guests = guests().await;

    // when: the invitation is made
    let invited = invited_by_ada_in(&guests, "copy_loom", &["lena@example.org"], Some("it")).await;

    // then: it goes out in English
    let (link, _) = links_of(&invited).remove(0);
    assert_eq!(
        guests.languages_told(&link).await,
        [Some(Language::English)]
    );
}

fn links_of(response: &TestResponse) -> Vec<(String, Option<String>)> {
    response
        .json::<Vec<IssuedInvitationResponse>>()
        .into_iter()
        .map(|made| (made.invitation.id, made.invitation.token))
        .collect()
}

#[tokio::test]
async fn an_address_whose_link_still_works_gets_that_link_again_and_a_new_one_once_its_person_joined()
 {
    // given: lena invited to the loom copy, her link listed
    let guests = guests().await;
    let first = links_of(&invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await);
    guests.settle().await;

    // when: she is invited again, beside tomas, her address written in capitals
    let again = invited_by_ada(
        &guests,
        "copy_loom",
        &["LENA@example.org", "tomas@example.net"],
    )
    .await;

    // then: she is given the same link, and tomas a new one
    again.assert_status(StatusCode::CREATED);
    let again = links_of(&again);
    assert_eq!(again[0], first[0]);
    assert_ne!(again[1].0, first[0].0);

    // when: she joins through her link, and is invited once more
    let token = first[0].1.clone().expect("a link made has a token");
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: "Lena".to_owned(),
            email: None,
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;
    let after_joining =
        links_of(&invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await);

    // then: a new link is made for her, as nobody else may join through the first
    assert_ne!(after_joining[0].0, first[0].0);
}

#[tokio::test]
async fn inviting_addresses_is_refused_for_none_one_that_is_no_address_or_too_many() {
    // given: ada, an owner of the loom project
    let guests = guests().await;
    let too_many: Vec<String> = (0..=MOST_PEOPLE_AT_ONCE)
        .map(|n| format!("reader{n}@example.org"))
        .collect();
    let too_many: Vec<&str> = too_many.iter().map(String::as_str).collect();
    let too_many_unread: Vec<&str> = vec!["no address"; MOST_PEOPLE_AT_ONCE + 1];

    // expect: each is refused, telling why
    for (emails, refused) in [
        (vec![], refused::NOBODY_MAY_JOIN),
        (
            vec!["lena@example.org", "jonas@example"],
            refused::EMAIL_INVALID,
        ),
        (too_many, refused::TOO_MANY_PEOPLE),
        (too_many_unread, refused::TOO_MANY_PEOPLE),
    ] {
        let response = invited_by_ada(&guests, "copy_loom", &emails).await;
        response.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(refusal(&response), refused);
    }
    // and: nothing was issued
    guests.settle().await;
    assert!(
        guests
            .as_("account_ada")
            .get("/guests/invitations?subject=reading_copy:copy_loom")
            .await
            .json::<Vec<GuestInvitationDTO>>()
            .is_empty()
    );
}

#[tokio::test]
async fn only_owners_and_authors_invite_people_and_only_to_a_copy_still_open() {
    // given: bea, a reader of the loom project
    let guests = guests().await;

    // when: bea invites an address to the loom copy
    let by_reader = guests
        .as_("account_bea")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on("copy_loom"),
            password: None,
            for_whom: ForWhomDTO::People {
                emails: vec!["lena@example.org".to_owned()],
                language: None,
                known: Vec::new(),
            },
        })
        .await;
    // and: ada invites one to the closed copy
    let to_closed = invited_by_ada(&guests, "copy_closed", &["lena@example.org"]).await;

    // then: both are refused
    assert_eq!(refusal(&by_reader), refused::INVITATIONS_FOR_AUTHORS);
    assert_eq!(refusal(&to_closed), refused::SUBJECT_CLOSED);
}

#[tokio::test]
async fn a_guest_who_joined_through_a_link_made_for_an_address_is_listed_with_that_address() {
    // given: lena invited by her address, beside a link for the writing group
    let guests = guests().await;
    let lena = links_of(&invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await);
    let group = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .issued();
    guests.settle().await;

    // when: lena joins through hers, and jonas through the group's
    for (token, name) in [
        (lena[0].1.clone().expect("a link made has a token"), "Lena"),
        (group.token.expect("a link made has a token"), "Jonas"),
    ] {
        guests
            .anyone()
            .post("/guests/join")
            .json(&JoinAsGuestRequest {
                token,
                name: name.to_owned(),
                email: None,
                password: None,
                consents: Vec::new(),
                language: None,
            })
            .await
            .assert_status(StatusCode::CREATED);
    }
    guests.settle().await;

    // then: each is listed with what they came through
    let listed = guests
        .as_("account_ada")
        .get("/guests?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<JoinedGuestDTO>>();
    let mut through: Vec<_> = listed
        .into_iter()
        .map(|joined| (joined.name.unwrap_or_default(), joined.through))
        .collect();
    through.sort_by(|one, other| one.0.cmp(&other.0));
    assert_eq!(
        through,
        [
            (
                "Jonas".to_owned(),
                ThroughDTO::Purpose("Writing group".to_owned())
            ),
            (
                "Lena".to_owned(),
                ThroughDTO::Address("lena@example.org".to_owned())
            ),
        ]
    );
}

#[tokio::test]
async fn a_link_made_for_an_address_tells_that_address_to_whoever_follows_it() {
    // given: lena invited by her address
    let guests = guests().await;
    let lena = links_of(&invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await);
    let token = lena[0].1.clone().expect("a link made has a token");
    guests.settle().await;

    // when: someone signed out follows her link
    let invited = guests
        .anyone()
        .post(INVITED_TO)
        .json(&following_link(&token))
        .await;

    // then: they are told the address it was made for, to join with
    invited.assert_status_ok();
    assert!(matches!(
        invited.json::<InvitedToDTO>(),
        InvitedToDTO::Open { email: Some(email), .. } if email == "lena@example.org"
    ));
}

#[tokio::test]
async fn an_address_invited_again_and_again_is_held_back_after_three_times() {
    // given: ada inviting lena to the loom copy three times
    let guests = guests().await;
    for _ in 0..3 {
        invited_by_ada(&guests, "copy_loom", &["lena@example.org"])
            .await
            .assert_status(StatusCode::CREATED);
    }

    // when: she invites lena a fourth time
    let response = invited_by_ada(&guests, "copy_loom", &["lena@example.org"]).await;

    // then: it is held back, so nobody mails one address again and again
    response.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refusal(&response), refused::TRIES_HELD_BACK);
    // and: another address is still invited
    invited_by_ada(&guests, "copy_loom", &["jonas@example.org"])
        .await
        .assert_status(StatusCode::CREATED);
}

#[tokio::test]
async fn a_batch_held_back_as_a_whole_uses_up_none_of_the_people_of_the_hour() {
    // given: ada, one person short of those one account may invite this hour
    let guests = guests().await;
    let addresses: Vec<String> = (1..guests_core::INVITING_GUESTS_ALLOWED.most)
        .map(|n| format!("reader{n}@example.org"))
        .collect();
    for batch in addresses.chunks(MOST_PEOPLE_AT_ONCE) {
        let batch: Vec<&str> = batch.iter().map(String::as_str).collect();
        invited_by_ada(&guests, "copy_loom", &batch)
            .await
            .assert_status(StatusCode::CREATED);
    }

    // when: she invites two more at once
    let response = invited_by_ada(
        &guests,
        "copy_loom",
        &["one.more@example.org", "two.more@example.org"],
    )
    .await;

    // then: both are held back
    response.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refusal(&response), refused::TRIES_HELD_BACK);
    // and: one of them is still invited on its own
    invited_by_ada(&guests, "copy_loom", &["two.more@example.org"])
        .await
        .assert_status(StatusCode::CREATED);
}

#[tokio::test]
async fn an_account_inviting_past_its_people_of_the_hour_is_held_back() {
    // given: ada having invited as many people as one account may this hour
    let guests = guests().await;
    let addresses: Vec<String> = (0..guests_core::INVITING_GUESTS_ALLOWED.most)
        .map(|n| format!("reader{n}@example.org"))
        .collect();
    for batch in addresses.chunks(MOST_PEOPLE_AT_ONCE) {
        let batch: Vec<&str> = batch.iter().map(String::as_str).collect();
        invited_by_ada(&guests, "copy_loom", &batch)
            .await
            .assert_status(StatusCode::CREATED);
    }

    // when: she invites one more
    let response = invited_by_ada(&guests, "copy_loom", &["one.more@example.org"]).await;

    // then: it waits for the next hour
    response.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refusal(&response), refused::TRIES_HELD_BACK);
}
