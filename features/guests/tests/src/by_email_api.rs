use axum::http::StatusCode;
use axum_test::TestResponse;
use guests_contract::{
    ForWhomDTO, GuestInvitationDTO, GuestsStatusResponse, IssuedInvitationResponse,
    JoinAsGuestRequest, MOST_ADDRESSES_AT_ONCE, MakeGuestInvitationsRequest, MeantDTO, refused,
};

use crate::support::{
    Guests, IssuingAnswer, an_invitation, guests, guests_mailing_nobody, on, refusal,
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
async fn a_link_to_pass_on_by_hand_is_issued_alone_and_never_mailed() {
    // given: ada, an owner of the loom project
    let guests = guests().await;

    // when: she makes a link for the writing group
    let made = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await;

    // then: one link is issued, for no address, and nothing is said of mail
    made.assert_status(StatusCode::CREATED);
    let told = made.json::<Vec<IssuedInvitationResponse>>();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].mailed, None);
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
            for_whom: ForWhomDTO::Addresses {
                emails: vec![
                    "lena@example.org".to_owned(),
                    "tomas@example.net".to_owned(),
                ],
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
    };
    assert_eq!(
        made,
        [
            (for_address("lena@example.org"), true),
            (for_address("tomas@example.net"), true),
        ]
    );
    // and: nothing is mailed yet
    assert!(invited.iter().all(|made| made.mailed == Some(false)));
    assert!(guests.mailbox.sent_to("lena@example.org").is_empty());
    assert!(guests.mailbox.sent_to("tomas@example.net").is_empty());
}

/// Ada inviting addresses to a copy, asking no password.
async fn invited_by_ada(guests: &Guests, copy: &str, emails: &[&str]) -> TestResponse {
    guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on(copy),
            password: None,
            for_whom: ForWhomDTO::Addresses {
                emails: emails.iter().map(|email| (*email).to_owned()).collect(),
            },
        })
        .await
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
    let too_many: Vec<String> = (0..=MOST_ADDRESSES_AT_ONCE)
        .map(|n| format!("reader{n}@example.org"))
        .collect();
    let too_many: Vec<&str> = too_many.iter().map(String::as_str).collect();

    // expect: each is refused, telling why
    for (emails, refused) in [
        (vec![], refused::NOBODY_MAY_JOIN),
        (
            vec!["lena@example.org", "jonas@example"],
            refused::EMAIL_INVALID,
        ),
        (too_many, refused::TOO_MANY_ADDRESSES),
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
async fn only_owners_and_authors_invite_addresses_and_only_to_a_copy_still_open() {
    // given: bea, a reader of the loom project
    let guests = guests().await;

    // when: bea invites an address to the loom copy
    let by_reader = guests
        .as_("account_bea")
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on("copy_loom"),
            password: None,
            for_whom: ForWhomDTO::Addresses {
                emails: vec!["lena@example.org".to_owned()],
            },
        })
        .await;
    // and: ada invites one to the closed copy
    let to_closed = invited_by_ada(&guests, "copy_closed", &["lena@example.org"]).await;

    // then: both are refused
    assert_eq!(refusal(&by_reader), refused::INVITATIONS_FOR_AUTHORS);
    assert_eq!(refusal(&to_closed), refused::SUBJECT_CLOSED);
}
