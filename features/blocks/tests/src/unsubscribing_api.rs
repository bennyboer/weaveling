use axum::http::StatusCode;
use axum_test::TestServer;
use blocks_core::{ListedSubject, UnsubscribeToken};
use email::EmailAddress;

use crate::wiring;
use crate::wiring::Wired;

fn ada() -> EmailAddress {
    EmailAddress::new("ada@example.com").expect("an address is fine")
}

fn bo() -> EmailAddress {
    EmailAddress::new("bo@example.com").expect("an address is fine")
}

/// The routes open to anyone, as someone signed out, or a mail program, calls them.
fn signed_out(wired: &Wired) -> TestServer {
    TestServer::new(blocks_rest::router(wired.blocks.clone()).served())
}

/// The token of the line at the end of every mail to the address.
fn token_for(wired: &Wired, address: &EmailAddress) -> String {
    UnsubscribeToken::for_address(address, &wired.address_key)
        .as_str()
        .to_owned()
}

/// Whether the address blocks every mail from the instance, as its own link lists it.
async fn gets_no_mail(wired: &Wired, address: &EmailAddress) -> bool {
    wired
        .blocks
        .blocks_of_address(wired.blocks.address_link_token_for(address).as_str())
        .await
        .expect("the link leads to the address's blocks")
        .iter()
        .any(|block| block.subject == ListedSubject::Instance)
}

async fn following(wired: &Wired, route: &str, token: &str) -> StatusCode {
    signed_out(wired)
        .post(&format!("/blocks/{route}?token={token}"))
        .await
        .status_code()
}

#[tokio::test]
async fn the_link_unsubscribes_its_address_and_no_other() {
    // given: the link from a mail to ada, followed signed out
    let wired = wiring::a_workbench().await;
    let token = crate::unsubscribing_api::token_for(&wired, &ada());

    // when: it unsubscribes
    let answer = crate::unsubscribing_api::following(&wired, "unsubscribe", &token).await;

    // then: ada gets no more mail, and bo still does
    assert_eq!(answer, StatusCode::NO_CONTENT);
    assert!(crate::unsubscribing_api::gets_no_mail(&wired, &ada()).await);
    assert!(!crate::unsubscribing_api::gets_no_mail(&wired, &bo()).await);
}

#[tokio::test]
async fn the_same_link_resubscribes_and_unsubscribes_again() {
    // given: ada unsubscribed by the link
    let wired = wiring::a_workbench().await;
    let token = crate::unsubscribing_api::token_for(&wired, &ada());
    crate::unsubscribing_api::following(&wired, "unsubscribe", &token).await;

    // when: she resubscribes
    let answer = crate::unsubscribing_api::following(&wired, "resubscribe", &token).await;

    // then: she gets mail again
    assert_eq!(answer, StatusCode::NO_CONTENT);
    assert!(!crate::unsubscribing_api::gets_no_mail(&wired, &ada()).await);

    // when: she unsubscribes once more
    crate::unsubscribing_api::following(&wired, "unsubscribe", &token).await;

    // then: she gets no more mail
    assert!(crate::unsubscribing_api::gets_no_mail(&wired, &ada()).await);
}

#[tokio::test]
async fn asking_twice_for_the_same_changes_nothing() {
    // given: ada's link
    let wired = wiring::a_workbench().await;
    let token = crate::unsubscribing_api::token_for(&wired, &ada());

    // when: she resubscribes without having unsubscribed, then unsubscribes twice
    let answers = [
        crate::unsubscribing_api::following(&wired, "resubscribe", &token).await,
        crate::unsubscribing_api::following(&wired, "unsubscribe", &token).await,
        crate::unsubscribing_api::following(&wired, "unsubscribe", &token).await,
    ];

    // then: each is answered alike, and she gets no more mail, blocked once
    assert_eq!(answers, [StatusCode::NO_CONTENT; 3]);
    assert_eq!(
        wired
            .blocks
            .blocks_of_address(wired.blocks.address_link_token_for(&ada()).as_str())
            .await
            .expect("the link leads to her blocks")
            .len(),
        1
    );
}

#[tokio::test]
async fn a_link_not_made_by_the_instance_leads_nowhere() {
    // given: a link cut short, and one made with another key
    let wired = wiring::a_workbench().await;
    let whole = crate::unsubscribing_api::token_for(&wired, &ada());
    let foreign = UnsubscribeToken::for_address(&ada(), &blocks_core::AddressKey::drawn())
        .as_str()
        .to_owned();

    for token in [&whole[..whole.len() - 2], foreign.as_str()] {
        for route in ["unsubscribe", "resubscribe"] {
            // when: it is followed
            let answer = crate::unsubscribing_api::following(&wired, route, token).await;

            // then: it leads nowhere
            assert_eq!(answer, StatusCode::NOT_FOUND, "{route}");
        }
    }
    // and: ada still gets mail
    assert!(!crate::unsubscribing_api::gets_no_mail(&wired, &ada()).await);
}

#[tokio::test]
async fn a_mail_program_unsubscribes_with_one_click() {
    // given: the List-Unsubscribe address of a mail to ada
    let wired = wiring::a_workbench().await;
    let token = crate::unsubscribing_api::token_for(&wired, &ada());

    // when: a mail program posts to it, as RFC 8058 asks
    let answer = crate::unsubscribing_api::signed_out(&wired)
        .post(&format!("/blocks/unsubscribe?token={token}"))
        .form(&[("List-Unsubscribe", "One-Click")])
        .await;

    // then: ada gets no more mail
    assert_eq!(answer.status_code(), StatusCode::NO_CONTENT);
    assert!(crate::unsubscribing_api::gets_no_mail(&wired, &ada()).await);
}

#[tokio::test]
async fn following_the_one_click_address_unsubscribes_nobody() {
    // given: the List-Unsubscribe address of a mail to ada
    let wired = wiring::a_workbench().await;
    let token = crate::unsubscribing_api::token_for(&wired, &ada());

    // when: something follows it, as a link checker in a mail program would
    let answer = crate::unsubscribing_api::signed_out(&wired)
        .get(&format!("/blocks/unsubscribe?token={token}"))
        .await;

    // then: it is refused, and ada still gets mail
    assert_eq!(answer.status_code(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(!crate::unsubscribing_api::gets_no_mail(&wired, &ada()).await);
}
