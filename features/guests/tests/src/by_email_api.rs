use axum::http::StatusCode;
use guests_contract::{
    ForWhomDTO, GuestsStatusResponse, IssuedInvitationResponse, MakeGuestInvitationsRequest,
};

use crate::support::{IssuingAnswer, an_invitation, guests, guests_mailing_nobody, on};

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
    assert_eq!(made.issued().email, None);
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
            (
                link.purpose.as_str(),
                link.email.as_deref(),
                link.at_most,
                link.asks_password,
            )
        })
        .collect();
    assert_eq!(
        made,
        [
            ("lena@example.org", Some("lena@example.org"), Some(1), true),
            (
                "tomas@example.net",
                Some("tomas@example.net"),
                Some(1),
                true
            ),
        ]
    );
    // and: nothing is mailed yet
    assert!(invited.iter().all(|made| made.mailed == Some(false)));
    assert!(guests.mailbox.sent_to("lena@example.org").is_empty());
    assert!(guests.mailbox.sent_to("tomas@example.net").is_empty());
}
