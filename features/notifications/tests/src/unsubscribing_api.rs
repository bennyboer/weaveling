use std::sync::Arc;

use axum::http::StatusCode;
use axum_test::TestServer;
use clock::FixedClock;
use email::EmailAddress;
use eventsourcing::InMemoryEventStore;
use notifications_catalog::{InMemoryAddressKeys, InMemoryKeptBlocks, InMemoryNoticeCatalog};
use notifications_contract::UnsubscribeLinkRequest;
use notifications_core::{AddressKeys, NotificationsCore, UnsubscribeToken};
use time::OffsetDateTime;
use transacting::InMemoryTransactions;

struct Served {
    notifications: NotificationsCore,
    keys: Arc<InMemoryAddressKeys>,
}

impl Served {
    fn signed_out(&self) -> TestServer {
        TestServer::new(notifications_rest::router(self.notifications.clone()).served())
    }

    async fn token_for(&self, address: &EmailAddress) -> String {
        let key = self.keys.key().await.expect("a key is at hand");

        UnsubscribeToken::for_address(address, &key)
            .as_str()
            .to_owned()
    }

    async fn is_unsubscribed(&self, address: &EmailAddress) -> bool {
        self.notifications
            .is_unsubscribed(address)
            .await
            .expect("asking should succeed")
    }
}

fn a_workbench() -> Served {
    let keys = Arc::new(InMemoryAddressKeys::new());

    Served {
        notifications: NotificationsCore::new(
            Arc::new(InMemoryEventStore::new()),
            Arc::new(InMemoryEventStore::new()),
            Arc::new(InMemoryEventStore::new()),
            Arc::new(InMemoryTransactions::new()),
            Arc::new(InMemoryNoticeCatalog::new()),
            Arc::new(InMemoryKeptBlocks::new()),
            Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
            keys.clone(),
        ),
        keys,
    }
}

fn ada() -> EmailAddress {
    EmailAddress::new("ada@example.com").expect("a valid address")
}

fn bo() -> EmailAddress {
    EmailAddress::new("bo@example.com").expect("a valid address")
}

fn the_link(token: String) -> UnsubscribeLinkRequest {
    UnsubscribeLinkRequest { token }
}

#[tokio::test]
async fn the_link_unsubscribes_its_address_and_no_other() {
    // given: the link from a mail to Ada, followed signed out
    let served = a_workbench();
    let token = served.token_for(&ada()).await;

    // when: it unsubscribes
    let answer = served
        .signed_out()
        .post("/notifications/unsubscribe")
        .add_query_params(the_link(token))
        .await;

    // then: Ada gets no more mail, and Bo still does
    assert_eq!(answer.status_code(), StatusCode::NO_CONTENT);
    assert!(served.is_unsubscribed(&ada()).await);
    assert!(!served.is_unsubscribed(&bo()).await);
}

#[tokio::test]
async fn the_same_link_resubscribes_and_unsubscribes_again() {
    // given: Ada unsubscribed by the link
    let served = a_workbench();
    let token = served.token_for(&ada()).await;
    let server = served.signed_out();
    server
        .post("/notifications/unsubscribe")
        .add_query_params(the_link(token.clone()))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // when: she resubscribes
    let answer = server
        .post("/notifications/resubscribe")
        .add_query_params(the_link(token.clone()))
        .await;

    // then: she gets mail again
    assert_eq!(answer.status_code(), StatusCode::NO_CONTENT);
    assert!(!served.is_unsubscribed(&ada()).await);

    // when: she unsubscribes once more
    server
        .post("/notifications/unsubscribe")
        .add_query_params(the_link(token))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: she gets no more mail
    assert!(served.is_unsubscribed(&ada()).await);
}

#[tokio::test]
async fn asking_twice_for_the_same_changes_nothing() {
    // given: Ada's link
    let served = a_workbench();
    let token = served.token_for(&ada()).await;
    let server = served.signed_out();

    // when: she resubscribes without having unsubscribed, then unsubscribes twice
    for (route, status) in [
        ("/notifications/resubscribe", StatusCode::NO_CONTENT),
        ("/notifications/unsubscribe", StatusCode::NO_CONTENT),
        ("/notifications/unsubscribe", StatusCode::NO_CONTENT),
    ] {
        server
            .post(route)
            .add_query_params(the_link(token.clone()))
            .await
            .assert_status(status);
    }

    // then: she is unsubscribed
    assert!(served.is_unsubscribed(&ada()).await);
}

#[tokio::test]
async fn a_link_not_made_by_the_instance_leads_nowhere() {
    // given: a link cut short, and one made with another key
    let served = a_workbench();
    let whole = served.token_for(&ada()).await;
    let cut_short = whole[..whole.len() - 2].to_owned();
    let foreign = UnsubscribeToken::for_address(
        &ada(),
        &InMemoryAddressKeys::new()
            .key()
            .await
            .expect("a key is at hand"),
    )
    .as_str()
    .to_owned();
    let server = served.signed_out();

    for token in [cut_short, foreign] {
        for route in ["/notifications/unsubscribe", "/notifications/resubscribe"] {
            // when: it is followed
            let answer = server
                .post(route)
                .add_query_params(the_link(token.clone()))
                .await;

            // then: it leads nowhere
            assert_eq!(answer.status_code(), StatusCode::NOT_FOUND);
        }
    }
    // and: Ada still gets mail
    assert!(!served.is_unsubscribed(&ada()).await);
}

#[tokio::test]
async fn a_mail_program_unsubscribes_with_one_click() {
    // given: the List-Unsubscribe address of a mail to Ada
    let served = a_workbench();
    let token = served.token_for(&ada()).await;

    // when: a mail program posts to it, as RFC 8058 asks
    let answer = served
        .signed_out()
        .post(&format!("/notifications/unsubscribe?token={token}"))
        .form(&[("List-Unsubscribe", "One-Click")])
        .await;

    // then: Ada gets no more mail
    assert_eq!(answer.status_code(), StatusCode::NO_CONTENT);
    assert!(served.is_unsubscribed(&ada()).await);
}

#[tokio::test]
async fn a_one_click_address_not_made_by_the_instance_leads_nowhere() {
    // given: a token cut short
    let served = a_workbench();
    let whole = served.token_for(&ada()).await;

    // when: a mail program posts to it
    let answer = served
        .signed_out()
        .post(&format!(
            "/notifications/unsubscribe?token={}",
            &whole[..whole.len() - 2]
        ))
        .form(&[("List-Unsubscribe", "One-Click")])
        .await;

    // then: it leads nowhere, and Ada still gets mail
    assert_eq!(answer.status_code(), StatusCode::NOT_FOUND);
    assert!(!served.is_unsubscribed(&ada()).await);
}

#[tokio::test]
async fn following_the_one_click_address_unsubscribes_nobody() {
    // given: the List-Unsubscribe address of a mail to Ada
    let served = a_workbench();
    let token = served.token_for(&ada()).await;

    // when: something follows it, as a link checker in a mail program would
    let answer = served
        .signed_out()
        .get(&format!("/notifications/unsubscribe?token={token}"))
        .await;

    // then: it is refused, and Ada still gets mail
    assert_eq!(answer.status_code(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(!served.is_unsubscribed(&ada()).await);
}
