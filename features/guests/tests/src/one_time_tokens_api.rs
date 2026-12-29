use axum::http::StatusCode;
use axum_test::TestResponse;
use clock::Clock;
use std::sync::Arc;

use feedback_contract::MENTIONED;
use guests_contract::{
    CameBackDTO, ComeBackRequest, GuestMentionToldDTO, JoinAsGuestRequest, JoinedGuestDTO,
    MENTION_TOLD, MentionQuoteDTO, MentionQuotedDTO, SubjectDTO, purpose, refused,
};
use guests_core::{GuestId, ONE_TIME_TOKEN_VALID_FOR};
use guests_messaging::TellMentionedGuestsListener;
use inbox::{InMemoryInbox, Inboxed};
use messaging::{FakePublisher, Listener, Message, RoutingKey};
use outbox::{InMemoryOutbox, Outbox};
use serde_json::json;
use time::Duration;
use transactions::InMemoryTransactions;

use crate::support::{
    Guests, IssuingAnswer, an_invitation, guest_session_set, guests, named, refusal,
};

/// Priya joined the loom through a link, with her address, consenting to be told of mentions by mail;
/// the guest she is.
async fn priya_joined() -> (Guests, GuestId) {
    let guests = guests().await;
    let priya = joined(
        &guests,
        "Priya",
        Some("priya@example.org"),
        &[purpose::MENTIONS_BY_MAIL],
    )
    .await;

    (guests, priya)
}

/// Someone joining the loom through a link of their own under a name, with the address given and consenting as asked;
/// the guest they are.
async fn joined(guests: &Guests, name: &str, email: Option<&str>, consents: &[&str]) -> GuestId {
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
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: name.to_owned(),
            email: email.map(str::to_owned),
            password: None,
            consents: consents.iter().map(|named| (*named).to_owned()).collect(),
            language: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    guests.settle().await;

    guests
        .as_("account_otto")
        .get("/guests?subject=reading_copy:copy_loom")
        .await
        .json::<Vec<JoinedGuestDTO>>()
        .into_iter()
        .find(|listed| listed.name.as_deref() == Some(name))
        .expect("they are listed among who joined")
        .guest
        .parse::<GuestId>()
        .expect("a guest listed has an id")
}

/// A one-time token issued for the guest as a mention calls for a mail, as the mail would carry it.
async fn issued_for(guests: &Guests, guest: &GuestId) -> String {
    guests
        .core
        .mention_mail_for(None, guest)
        .await
        .expect("issuing should succeed")
        .expect("the guest is mailed")
        .token
        .written()
}

/// Signing in once with the token, signed out.
async fn signing_in_once(guests: &Guests, token: &str) -> TestResponse {
    guests
        .anyone()
        .post("/guests/sessions/once")
        .json(&ComeBackRequest {
            token: token.to_owned(),
        })
        .await
}

#[tokio::test]
async fn a_one_time_token_signs_a_guest_in_as_themselves_once() {
    // given: a one-time token issued for priya
    let (guests, priya) = priya_joined().await;
    let once = issued_for(&guests, &priya).await;

    // when: she signs in with it
    let signed_in = signing_in_once(&guests, &once).await;

    // then: she is welcomed by name, to what she reads, a session begun
    signed_in.assert_status_ok();
    let session = guest_session_set(&signed_in).expect("signing in begins a session");
    assert!(!session.contains(&once));
    assert_eq!(
        signed_in.json::<CameBackDTO>(),
        CameBackDTO {
            name: "Priya".to_owned(),
            subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
        }
    );

    // when: the token is followed again
    let again = signing_in_once(&guests, &once).await;

    // then: it leads nowhere, and begins no session
    again.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(guest_session_set(&again), None);
}

#[tokio::test]
async fn a_one_time_token_run_out_or_made_up_leads_nowhere_while_another_still_signs_in() {
    // given: two one-time tokens issued for priya, the second a day after the first
    let (guests, priya) = priya_joined().await;
    let first = issued_for(&guests, &priya).await;
    let issued_at = guests.clock.now();
    guests.clock.set(issued_at + Duration::days(1));
    let second = issued_for(&guests, &priya).await;

    // when: a week after the first, both are followed, and tokens made up
    guests.clock.set(issued_at + ONE_TIME_TOKEN_VALID_FOR);
    let run_out = signing_in_once(&guests, &first).await;
    let guessed = signing_in_once(&guests, &format!("{priya}.0123456789abcdef")).await;
    let nobody = signing_in_once(&guests, "guest_nobody.0123456789abcdef").await;
    let nonsense = signing_in_once(&guests, "nonsense").await;

    // then: the first has run out, and those made up lead nowhere
    for nowhere in [&run_out, &guessed, &nobody, &nonsense] {
        nowhere.assert_status(StatusCode::NOT_FOUND);
        assert_eq!(guest_session_set(nowhere), None);
    }
    // and: the second still signs her in
    signing_in_once(&guests, &second).await.assert_status_ok();
}

#[tokio::test]
async fn a_guest_shut_out_is_told_so_and_signs_in_with_the_token_once_let_back_in() {
    // given: a one-time token issued for priya, and otto, an author, shut her out
    let (guests, priya) = priya_joined().await;
    let once = issued_for(&guests, &priya).await;
    guests
        .as_("account_otto")
        .put(&format!("/guests/{priya}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // when: she signs in with it
    let shut_out = signing_in_once(&guests, &once).await;

    // then: she is told she was shut out, and no session begins
    assert_eq!(refusal(&shut_out), refused::SHUT_OUT);
    assert_eq!(guest_session_set(&shut_out), None);

    // when: otto lets her back in, and she signs in with it again
    guests
        .as_("account_otto")
        .delete(&format!("/guests/{priya}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;
    let let_in = signing_in_once(&guests, &once).await;

    // then: it signs her in, as it was not used
    let_in.assert_status_ok();
}

#[tokio::test]
async fn a_mention_calls_for_a_mail_with_a_one_time_token_where_the_guest_consents_to_it() {
    // given: priya joined the loom with her address, consenting to be told of mentions by mail
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    let priya = joined(
        &guests,
        "Priya",
        Some("priya@example.org"),
        &[purpose::MENTIONS_BY_MAIL],
    )
    .await;

    // when: she is mentioned
    let mail = guests
        .core
        .mention_mail_for(None, &priya)
        .await
        .expect("telling should succeed")
        .expect("she is mailed");

    // then: she is mailed at her address, in the loom, with a token that signs her in once
    assert_eq!(mail.email.as_str(), "priya@example.org");
    assert_eq!(mail.project.as_str(), "project_loom");
    signing_in_once(&guests, &mail.token.written())
        .await
        .assert_status_ok();
}

#[tokio::test]
async fn a_guest_not_consenting_without_an_address_shut_out_or_not_there_is_mailed_nothing() {
    // given: jonas, with his address but not consenting, and lena without one though ticking the box
    let guests = guests().await;
    let not_consenting = joined(&guests, "Jonas", Some("jonas@example.org"), &[]).await;
    let without = joined(&guests, "Lena", None, &[purpose::MENTIONS_BY_MAIL]).await;
    // and: marta consenting, then shut out by otto
    let shut_out = joined(
        &guests,
        "Marta",
        Some("marta@example.org"),
        &[purpose::MENTIONS_BY_MAIL],
    )
    .await;
    guests
        .as_("account_otto")
        .put(&format!("/guests/{shut_out}/shut-out"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;

    // when: each is mentioned, and a guest that is not there
    let mut mailed = Vec::new();
    for guest in [
        not_consenting,
        without,
        shut_out,
        GuestId::generate(guests.clock.now()),
    ] {
        mailed.push(
            guests
                .core
                .mention_mail_for(None, &guest)
                .await
                .expect("telling should succeed")
                .is_some(),
        );
    }

    // then: none is mailed
    assert_eq!(mailed, [false, false, false, false]);
}

/// The feedback telling that ada's piece mentions the guests, by their ids.
fn ada_mentioned(guests: &[&GuestId]) -> Message {
    Message::opening(
        RoutingKey::parse(MENTIONED).expect("a declared key"),
        json!({
            "event": {
                "version": 0,
                "name": "MENTIONED",
                "accounts": ["account_bea"],
                "guests": guests.iter().map(ToString::to_string).collect::<Vec<_>>(),
            },
            "aggregate": { "id": "feedback_1", "kind": "feedback", "version": 3 },
            "agent": { "kind": "account", "id": "account_ada" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": "project_loom" },
        }),
        clock::at(1_700_000_000),
    )
}

/// What the guests tell once they hear the mention, as whoever mails it hears it.
async fn told_of(guests: &Guests, mention: &Message) -> Vec<GuestMentionToldDTO> {
    let heard = Arc::new(FakePublisher::default());
    let outbox = Arc::new(InMemoryOutbox::new(heard.clone(), guests.clock.clone()));
    let listener = Inboxed::new(
        TellMentionedGuestsListener::new(guests.core.clone(), outbox.clone(), guests.clock.clone()),
        Arc::new(InMemoryTransactions::new()),
        Arc::new(InMemoryInbox::new(guests.clock.clone())),
    );
    assert!(listener.hears(&mention.routing));
    listener
        .handle(mention)
        .await
        .expect("a mention is taken in");
    outbox.deliver(16).await.expect("delivering should succeed");

    heard
        .heard()
        .iter()
        .filter(|told| told.routing.to_string() == MENTION_TOLD)
        .map(|told| {
            serde_json::from_value(told.payload.clone()).expect("a mention told reads back")
        })
        .collect()
}

#[tokio::test]
async fn a_guest_mentioned_is_told_the_quote_each_guest_in_it_named_as_they_joined() {
    // given: priya joined the loom with her address, consenting to be told of mentions by mail
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Chapters 1\u{2013}3").await;
    let priya = joined(
        &guests,
        "Priya",
        Some("priya@example.org"),
        &[purpose::MENTIONS_BY_MAIL],
    )
    .await;
    let mut mention = ada_mentioned(&[&priya]);
    mention.payload["event"]["quote"] = json!({
        "passage": "The fishing boats.",
        "said": [
            { "guest": priya.to_string() },
            { "text": " and " },
            { "guest": GuestId::generate(guests.clock.now()).to_string() },
            { "account": "account_bea" },
        ],
    });

    // when: the feedback tells that ada's piece mentions her, quoting it
    let told = told_of(&guests, &mention).await;

    // then: she is told the quote, herself by her name, a guest never heard of unnamed, bea by her account
    assert_eq!(
        told[0].quote,
        Some(MentionQuoteDTO {
            passage: Some("The fishing boats.".to_owned()),
            said: vec![
                MentionQuotedDTO::Guest(Some("Priya".to_owned())),
                MentionQuotedDTO::Text(" and ".to_owned()),
                MentionQuotedDTO::Guest(None),
                MentionQuotedDTO::Account("account_bea".to_owned()),
            ],
        })
    );
}

#[tokio::test]
async fn a_guest_mentioned_is_told_with_a_token_that_signs_them_in_once_and_nobody_else_is() {
    // given: priya joined the loom with her address, consenting to be told of mentions by mail, and jonas not
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    let priya = joined(
        &guests,
        "Priya",
        Some("priya@example.org"),
        &[purpose::MENTIONS_BY_MAIL],
    )
    .await;
    let jonas = joined(&guests, "Jonas", Some("jonas@example.org"), &[]).await;

    // when: the feedback tells that ada's piece mentions them both
    let told = told_of(&guests, &ada_mentioned(&[&priya, &jonas])).await;

    // then: priya alone is told, at her address, of ada's piece on the loom's copy, by its name,
    // in the language she joined in
    let [mail] = told.as_slice() else {
        panic!("one guest is told, not {told:?}");
    };
    assert_eq!(
        (
            mail.guest.as_str(),
            mail.email.as_str(),
            mail.feedback.as_str(),
            mail.project.as_str(),
            &mail.subject,
            mail.subject_name.as_str(),
            mail.mentioned_by.as_deref(),
            mail.language.as_deref(),
        ),
        (
            priya.to_string().as_str(),
            "priya@example.org",
            "feedback_1",
            "project_loom",
            &SubjectDTO::ReadingCopy("copy_loom".to_owned()),
            "Chapters 1–3",
            Some("account_ada"),
            Some("en"),
        )
    );
    // and: the token she is told signs her in once
    signing_in_once(&guests, &mail.token)
        .await
        .assert_status_ok();
    signing_in_once(&guests, &mail.token)
        .await
        .assert_status(StatusCode::NOT_FOUND);
}
