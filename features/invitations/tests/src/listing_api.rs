use acting::Acting;
use axum::Extension;
use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use email::EmailAddress;
use eventsourcing::Version;
use invitations_contract::{InvitationPageDTO, InvitationSummaryDTO, ScopeDTO, refused};
use invitations_core::{
    DeclineReason, InvitationCatalog, InvitationId, InvitationSummary, InvitationTokenDigest,
    Outcome, Scope,
};
use invitations_rest::PAGE;
use serde_json::Value;
use time::Duration;
use transactions::{InMemoryTransactions, Transactions};

use crate::wiring;
use crate::wiring::Wired;

fn served_to(wired: &Wired, acting: Acting) -> TestServer {
    TestServer::new(
        invitations_rest::router(wired.invitations.clone())
            .served_as(acting.agent.clone())
            .layer(Extension(acting)),
    )
}

fn a_summary(seconds: i64, to: &str, outcome: Outcome) -> InvitationSummary {
    InvitationSummary {
        id: InvitationId::generate(clock::at(seconds)),
        version: Version::of(1),
        to: EmailAddress::new(to).expect("a plain address"),
        digest: InvitationTokenDigest::kept(format!("digest for {to} at {seconds}")),
        issued_by: None,
        issued_at: clock::at(seconds),
        until: clock::at(seconds) + Duration::days(7),
        outcome,
        retire_after: clock::at(seconds) + Duration::days(7),
        scope: Scope::Instance,
        for_account: None,
    }
}

async fn remembered(wired: &Wired, summary: &InvitationSummary) {
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    wired
        .catalog
        .remember(&mut transaction, summary)
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

fn refused_as(response: &TestResponse, status: StatusCode, kind: &str) {
    response.assert_status(status);
    assert_eq!(response.json::<Value>()["type"], kind);
}

#[tokio::test]
async fn an_operator_sees_the_open_the_expired_and_the_declined_newest_first() {
    // given: an expired, a declined and an open invitation listed
    let wired = wiring::a_workbench();
    let now = 1_700_000_000;
    let expired = a_summary(now - 8 * 86_400, "old@example.com", Outcome::Open);
    let declined = a_summary(
        now - 3_600,
        "ada@example.com",
        Outcome::Declined(DeclineReason::AddressHasAccount),
    );
    let open = a_summary(now - 60, "grace@example.com", Outcome::Open);
    for summary in [&expired, &declined, &open] {
        remembered(&wired, summary).await;
    }
    // and: an accepted one
    remembered(
        &wired,
        &a_summary(now - 120, "hedy@example.com", Outcome::Accepted),
    )
    .await;

    // when: an operator asks for the list
    let page: InvitationPageDTO = served_to(&wired, wiring::an_operator())
        .get("/invitations")
        .await
        .json();

    // then: it sees the open, the declined and the expired, newest first
    assert_eq!(
        page,
        InvitationPageDTO {
            invitations: vec![
                InvitationSummaryDTO {
                    id: open.id.to_string(),
                    version: 1,
                    email: Some("grace@example.com".to_owned()),
                    account: None,
                    name: None,
                    issued_at: "2023-11-14T22:12:20Z".to_owned(),
                    until: "2023-11-21T22:12:20Z".to_owned(),
                    status: "open".to_owned(),
                    declined_for: None,
                    scope: ScopeDTO::Instance,
                },
                InvitationSummaryDTO {
                    id: declined.id.to_string(),
                    version: 1,
                    email: Some("ada@example.com".to_owned()),
                    account: None,
                    name: None,
                    issued_at: "2023-11-14T21:13:20Z".to_owned(),
                    until: "2023-11-21T21:13:20Z".to_owned(),
                    status: "declined".to_owned(),
                    declined_for: Some("address-has-account".to_owned()),
                    scope: ScopeDTO::Instance,
                },
                InvitationSummaryDTO {
                    id: expired.id.to_string(),
                    version: 1,
                    email: Some("old@example.com".to_owned()),
                    account: None,
                    name: None,
                    issued_at: "2023-11-06T22:13:20Z".to_owned(),
                    until: "2023-11-13T22:13:20Z".to_owned(),
                    status: "expired".to_owned(),
                    declined_for: None,
                    scope: ScopeDTO::Instance,
                },
            ],
            next: None,
        }
    );
}

#[tokio::test]
async fn a_long_list_comes_in_pages_and_the_next_goes_on_after_the_last() {
    // given: one invitation more than a page holds
    let wired = wiring::a_workbench();
    let pages = i64::try_from(PAGE).expect("a page fits");
    for n in 0..=pages {
        remembered(
            &wired,
            &a_summary(
                1_699_000_000 + n,
                &format!("someone{n}@example.com"),
                Outcome::Open,
            ),
        )
        .await;
    }
    let server = served_to(&wired, wiring::an_operator());

    // when: an operator asks for the first page and the next
    let first: InvitationPageDTO = server.get("/invitations").await.json();
    let next: InvitationPageDTO = server
        .get("/invitations")
        .add_query_param("after", first.next.as_deref().expect("there is more"))
        .await
        .json();

    // then: the first page is full
    assert_eq!(first.invitations.len(), PAGE);
    // and: the next holds the oldest alone and promises no more
    assert_eq!(next.invitations.len(), 1);
    assert_eq!(
        next.invitations[0].email.as_deref(),
        Some("someone0@example.com")
    );
    assert_eq!(next.next, None);
}

#[tokio::test]
async fn only_an_operator_sees_the_list_and_no_page_begins_after_nonsense() {
    // given: an operator and someone who is not
    let wired = wiring::a_workbench();

    // then: who is not is refused the list
    refused_as(
        &served_to(&wired, wiring::no_operator())
            .get("/invitations")
            .await,
        StatusCode::FORBIDDEN,
        refused::NOT_AN_OPERATOR,
    );
    // and: the operator is refused a page after nonsense
    refused_as(
        &served_to(&wired, wiring::an_operator())
            .get("/invitations")
            .add_query_param("after", "not-an-id")
            .await,
        StatusCode::BAD_REQUEST,
        refused::INVITATION_ID_INVALID,
    );
}

#[tokio::test]
async fn a_list_that_fills_one_page_exactly_promises_no_next() {
    // given: invitations filling one page exactly
    let wired = wiring::a_workbench();
    let pages = i64::try_from(PAGE).expect("a page fits");
    for n in 0..pages {
        remembered(
            &wired,
            &a_summary(
                1_699_000_000 + n,
                &format!("someone{n}@example.com"),
                Outcome::Open,
            ),
        )
        .await;
    }

    // when: an operator asks for the list
    let page: InvitationPageDTO = served_to(&wired, wiring::an_operator())
        .get("/invitations")
        .await
        .json();

    // then: it is that page, promising no next
    assert_eq!(page.invitations.len(), PAGE);
    assert_eq!(page.next, None);
}

#[tokio::test]
async fn an_operator_sees_why_each_invitation_was_declined() {
    // given: an invitation declined for its address having an account and one turned down
    let wired = wiring::a_workbench();
    let now = 1_700_000_000;
    let had_an_account = a_summary(
        now - 120,
        "ada@example.com",
        Outcome::Declined(DeclineReason::AddressHasAccount),
    );
    let turned_down = a_summary(
        now - 60,
        "grace@example.com",
        Outcome::Declined(DeclineReason::TurnedDown),
    );
    for summary in [&had_an_account, &turned_down] {
        remembered(&wired, summary).await;
    }

    // when: an operator asks for the list
    let page: InvitationPageDTO = served_to(&wired, wiring::an_operator())
        .get("/invitations")
        .await
        .json();

    // then: it sees why each was declined
    let told: Vec<_> = page
        .invitations
        .iter()
        .map(|summary| {
            (
                summary.email.as_deref().unwrap_or_default(),
                summary.status.as_str(),
                summary.declined_for.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        told,
        vec![
            ("grace@example.com", "declined", Some("turned-down")),
            ("ada@example.com", "declined", Some("address-has-account")),
        ]
    );
}
