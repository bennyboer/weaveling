use axum::http::StatusCode;
use blocks_contract::{BLOCKED, LIFTED};
use guests_contract::{JoinAsGuestRequest, JoinedDTO};
use serde_json::json;

use crate::support::{
    Guests, IssuingAnswer, an_invitation, guests, guests_mailing_at_most, told_of,
};

/// The token of a link ada made to the loom, for anyone.
async fn a_link(guests: &Guests) -> String {
    let token = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .issued()
        .token
        .expect("a link made has a token");
    guests.settle().await;

    token
}

/// Someone joining through the link under a name, leaving the address; answers whether their own link was mailed.
async fn joins_leaving(guests: &Guests, token: &str, name: &str, email: &str) -> bool {
    let joined = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token: token.to_owned(),
            name: name.to_owned(),
            email: Some(email.to_owned()),
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await;
    joined.assert_status(StatusCode::CREATED);

    joined.json::<JoinedDTO>().mailed
}

/// The blocks telling that an address blocks, or no longer blocks, every mail from the instance.
fn mail_blocked(guests: &Guests, email: &str, version: u64, lifted: bool) -> messaging::Message {
    let (routing, event) = match lifted {
        true => (LIFTED, json!({ "version": version, "name": "LIFTED" })),
        false => (
            BLOCKED,
            json!({
                "version": version,
                "name": "BLOCKED",
                "by": { "kind": "address", "id": guests.digest_of(email) },
                "subject": { "kind": "instance" },
                "from": "mailing",
            }),
        ),
    };

    told_of(routing, "block", "block_1", version, event)
}

#[tokio::test]
async fn one_address_is_mailed_its_own_link_on_joining_only_so_often() {
    // given: a link to the loom
    let guests = guests().await;
    let token = a_link(&guests).await;

    // when: someone joins through it four times over, each time leaving the same stranger's address
    let mut mailed = Vec::new();
    for name in ["One", "Two", "Three", "Four"] {
        mailed.push(joins_leaving(&guests, &token, name, "stranger@example.org").await);
    }

    // then: each joins, but only the first three are mailed
    assert_eq!(
        mailed,
        [true, true, true, false],
        "whoever holds a link must not make the instance mail one address without end"
    );
    assert_eq!(guests.mailbox.sent_to("stranger@example.org").len(), 3);
    // and: another address is mailed as before
    assert!(joins_leaving(&guests, &token, "Priya", "priya@example.org").await);
}

#[tokio::test]
async fn an_address_blocking_mail_from_the_instance_is_mailed_nothing_on_joining_until_it_lifts_the_block()
 {
    // given: a link to the loom
    let guests = guests().await;
    let token = a_link(&guests).await;

    // when: priya's address blocks every mail from the instance
    guests
        .told(mail_blocked(&guests, "priya@example.org", 1, false))
        .await;

    // then: someone joining with it joins, and nothing is mailed to it
    assert!(!joins_leaving(&guests, &token, "Priya", "priya@example.org").await);
    assert!(guests.mailbox.sent_to("priya@example.org").is_empty());
    // when: the block is lifted
    guests
        .told(mail_blocked(&guests, "priya@example.org", 2, true))
        .await;
    // then: joining with it is mailed again
    assert!(joins_leaving(&guests, &token, "Priya", "priya@example.org").await);
}

#[tokio::test]
async fn own_links_mailed_to_guests_are_capped_each_hour_on_their_own() {
    // given: an instance mailing guests at most two own links each hour
    let guests = guests_mailing_at_most(2).await;
    let token = a_link(&guests).await;

    // when: three join, each leaving an address of their own
    let mailed = [
        joins_leaving(&guests, &token, "One", "one@example.org").await,
        joins_leaving(&guests, &token, "Two", "two@example.org").await,
        joins_leaving(&guests, &token, "Three", "three@example.org").await,
    ];

    // then: the third is not mailed
    assert_eq!(mailed, [true, true, false]);
}
