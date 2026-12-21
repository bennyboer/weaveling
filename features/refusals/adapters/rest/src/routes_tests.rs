use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use axum::http::StatusCode;
use axum_test::TestServer;
use clock::FixedClock;
use eventsourcing::Agent;
use live::Broadcaster;
use live::testing::Subscriber;
use messaging::{ListenerName, Message, RoutingKey};
use refusals_catalog::InMemoryRefusalCatalog;
use refusals_contract::{RefusalDTO, RefusalsFoundDTO, RefusalsSummaryDTO, refused};
use refusals_core::{
    GivenUp, RETRIABLE_FOR, RefusalCatalog, RefusalId, RefusalsCore, RefusalsStores,
};
use time::macros::datetime;
use time::{Duration, OffsetDateTime};
use transacting::{InMemoryTransactions, Transactions};

use crate::TellingRefusals;

const OCCURRED: OffsetDateTime = datetime!(2026-10-08 09:00 UTC);

const GIVEN_UP: OffsetDateTime = datetime!(2026-10-08 09:01 UTC);

const ASKED: OffsetDateTime = datetime!(2026-10-08 10:00 UTC);

const CATALOGUING: &str = "catalogue-idea";

const UNWIRED: &str = "a-listener-taken-out-since";

struct Refused {
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn RefusalCatalog>,
    kept: AtomicI64,
    server: TestServer,
    live: TestServer,
}

impl Refused {
    fn nothing_yet() -> Self {
        let broadcaster = Broadcaster::new();
        let transactions: Arc<dyn Transactions> = Arc::new(InMemoryTransactions::new());
        let catalog: Arc<dyn RefusalCatalog> = Arc::new(TellingRefusals::around(
            Arc::new(InMemoryRefusalCatalog::new()),
            broadcaster.clone(),
        ));
        let clock = Arc::new(FixedClock::new(ASKED));
        let refusals = RefusalsCore::new(
            RefusalsStores {
                transactions: transactions.clone(),
                catalog: catalog.clone(),
            },
            clock.clone(),
        );
        let server = TestServer::builder()
            .http_transport()
            .build(crate::router(refusals.clone(), clock).served_as(Agent::Local));
        let live = TestServer::builder().http_transport().build(
            live::live_socket(live::Topics::of(vec![crate::topic(refusals, broadcaster)]))
                .served_as(Agent::Local),
        );

        Self {
            transactions,
            catalog,
            kept: AtomicI64::new(0),
            server,
            live,
        }
    }

    async fn followed(&self) -> Subscriber {
        let mut socket = Subscriber::on(&self.live).await;
        socket.subscribe("refusals", "refusals", &[]).await;

        socket
    }

    async fn given_up_on(&self, routing: &str) {
        self.given_up_by(CATALOGUING, routing).await;
    }

    async fn given_up_by(&self, listener: &str, routing: &str) {
        self.given_up_on_what_happened(listener, routing, OCCURRED)
            .await;
    }

    async fn given_up_on_what_happened(
        &self,
        listener: &str,
        routing: &str,
        occurred: OffsetDateTime,
    ) {
        let message = Message::opening(
            RoutingKey::parse(routing).expect("a plain key is fine"),
            serde_json::json!({ "nothing": "much" }),
            occurred,
        );
        let nth = self.kept.fetch_add(1, Ordering::SeqCst);
        let mut transaction = self
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        self.catalog
            .keep(
                &mut transaction,
                RefusalId::generate(GIVEN_UP + Duration::milliseconds(nth)),
                &GivenUp {
                    listener: ListenerName::parse(listener).expect("a plain name is fine"),
                    message,
                    attempts: 5,
                    why: "the projection had not landed".to_owned(),
                    at: GIVEN_UP,
                },
            )
            .await
            .expect("keeping should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");
    }

    /// Every refusal, the acknowledged too, the oldest first.
    async fn listed(&self) -> Vec<RefusalDTO> {
        let mut every = self
            .found("/refusals?acknowledged_too=true&at_most=1000")
            .await
            .refusals;
        every.reverse();

        every
    }

    async fn found(&self, asked: &str) -> RefusalsFoundDTO {
        let response = self.server.get(asked).await;
        response.assert_status_ok();

        response.json()
    }

    async fn summary(&self) -> RefusalsSummaryDTO {
        let response = self.server.get("/refusals/summary").await;
        response.assert_status_ok();

        response.json()
    }

    async fn acknowledged(&self, id: &str) {
        self.server
            .post(&format!("/refusals/{id}/acknowledge"))
            .await
            .assert_status(StatusCode::NO_CONTENT);
    }
}

fn routings(found: &RefusalsFoundDTO) -> Vec<&str> {
    found
        .refusals
        .iter()
        .map(|refusal| refusal.routing.as_str())
        .collect()
}

async fn told(socket: &mut Subscriber) -> serde_json::Value {
    socket.frame().await
}

#[tokio::test]
async fn the_refusals_found_are_the_newest_twenty_unless_more_are_asked_for() {
    // given: twenty-two refused messages
    let refused = Refused::nothing_yet();
    for nth in 0..22 {
        refused.given_up_on(&format!("idea.captured{nth}")).await;
    }

    // when: the refusals are found
    let found = refused.found("/refusals").await;

    // then: the newest twenty come, the newest first
    assert_eq!(found.refusals.len(), 20);
    assert_eq!(found.refusals[0].routing, "idea.captured21");
    // and: all twenty-two are counted
    assert_eq!(found.matching, 22);

    // when: more are asked for
    let more = refused.found("/refusals?at_most=40").await;

    // then: all come
    assert_eq!(more.refusals.len(), 22);
}

#[tokio::test]
async fn the_refusals_are_found_by_listener_with_every_listener_counted() {
    // given: two messages refused by one listener and one by another
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    refused.given_up_by(UNWIRED, "idea.retitled").await;
    refused.given_up_on("idea.dropped").await;

    // when: those of the first listener are found
    let found = refused.found("/refusals?listener=catalogue-idea").await;

    // then: only its own come
    assert_eq!(routings(&found), vec!["idea.dropped", "idea.captured"]);
    assert_eq!(found.matching, 2);
    // and: every listener is counted, to pick another
    let counted: Vec<(&str, i64)> = found
        .listeners
        .iter()
        .map(|listener| (listener.listener.as_str(), listener.refused))
        .collect();
    assert_eq!(counted, vec![(CATALOGUING, 2), (UNWIRED, 1)]);
}

#[tokio::test]
async fn the_acknowledged_are_found_only_when_asked_for() {
    // given: two refused messages, the first acknowledged
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    refused.given_up_on("idea.retitled").await;
    refused.acknowledged(&refused.listed().await[0].id).await;

    // when: the refusals are found
    let found = refused.found("/refusals").await;

    // then: only the one not acknowledged comes
    assert_eq!(
        routings(&found),
        vec!["idea.retitled"],
        "after an outage the operator looks at what is still open"
    );

    // when: the acknowledged are asked for too
    let all = refused.found("/refusals?acknowledged_too=true").await;

    // then: both come
    assert_eq!(routings(&all), vec!["idea.retitled", "idea.captured"]);
}

#[tokio::test]
async fn the_refusals_found_say_how_many_are_too_old_to_try_again() {
    // given: a change refused long ago and one lately
    let refused = Refused::nothing_yet();
    refused
        .given_up_on_what_happened(
            CATALOGUING,
            "idea.captured",
            ASKED - RETRIABLE_FOR - Duration::seconds(1),
        )
        .await;
    refused.given_up_on("idea.retitled").await;

    // when: the refusals are found
    let found = refused.found("/refusals").await;

    // then: one of the two is too old, and listed so
    assert_eq!(found.matching, 2);
    assert_eq!(found.too_old, 1);
    assert_eq!(
        found
            .refusals
            .iter()
            .map(|refusal| refusal.may_be_tried_again)
            .collect::<Vec<_>>(),
        vec![true, false]
    );
}

#[tokio::test]
async fn a_listener_that_is_no_listeners_name_is_a_bad_request() {
    // given: nothing refused
    let refused = Refused::nothing_yet();

    // when: the refusals of a listener named wrongly are found
    let response = refused
        .server
        .get("/refusals?listener=Not%20A%20Name")
        .await;

    // then: it is a bad request
    response.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(
        response.json::<serde_json::Value>()["type"],
        refused::LISTENER_INVALID
    );
}

#[tokio::test]
async fn the_refusals_summary_tells_the_alarm_what_it_needs() {
    // given: nothing refused
    let refused = Refused::nothing_yet();

    // expect: the summary says there is nothing
    assert_eq!(
        refused.summary().await,
        RefusalsSummaryDTO {
            any: false,
            newest_not_acknowledged: None,
        }
    );

    // given: two refused messages, the newer acknowledged
    refused.given_up_on("idea.captured").await;
    refused.given_up_on("idea.retitled").await;
    let listed = refused.listed().await;
    refused.acknowledged(&listed[1].id).await;

    // expect: the older is the newest not acknowledged
    assert_eq!(
        refused.summary().await,
        RefusalsSummaryDTO {
            any: true,
            newest_not_acknowledged: Some(listed[0].id.clone()),
        }
    );
}

#[tokio::test]
async fn nothing_refused_is_an_empty_list() {
    // given: nothing refused
    let refused = Refused::nothing_yet();

    // when: the refusals are listed
    let listed = refused.listed().await;

    // then: the list is empty
    assert!(listed.is_empty());
}

#[tokio::test]
async fn a_refused_message_is_listed_with_what_why_and_when() {
    // given: a refused message
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;

    // when: the refusals are listed
    let listed = refused.listed().await;

    // then: it is listed with what, why and when, named by a refusal's id
    assert_eq!(listed.len(), 1);
    assert!(listed[0].id.starts_with("refusal_"));
    assert_eq!(listed[0].listener, "catalogue-idea");
    assert_eq!(listed[0].routing, "idea.captured");
    assert_eq!(listed[0].attempts, 5);
    assert_eq!(listed[0].why, "the projection had not landed");
    assert_eq!(listed[0].occurred_at, "2026-10-08T09:00:00Z");
    assert_eq!(listed[0].given_up_at, "2026-10-08T09:01:00Z");
    assert_eq!(listed[0].acknowledged_at, None);
    assert!(listed[0].may_be_tried_again);
}

#[tokio::test]
async fn acknowledging_keeps_the_message_but_marks_it_seen() {
    // given: two refused messages
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    refused.given_up_on("idea.retitled").await;
    let id = refused.listed().await[0].id.clone();

    // when: the first is acknowledged
    let response = refused
        .server
        .post(&format!("/refusals/{id}/acknowledge"))
        .await;

    // then: both stay listed with only the first marked seen
    response.assert_status(StatusCode::NO_CONTENT);
    let listed: Vec<_> = refused
        .listed()
        .await
        .into_iter()
        .map(|refusal| (refusal.routing, refusal.acknowledged_at))
        .collect();
    assert_eq!(
        listed,
        vec![
            (
                "idea.captured".to_owned(),
                Some("2026-10-08T10:00:00Z".to_owned())
            ),
            ("idea.retitled".to_owned(), None),
        ],
        "an acknowledged refusal stays listed, so it can still be tried again"
    );
}

#[tokio::test]
async fn acknowledging_something_already_gone_is_harmless() {
    // given: nothing refused
    let refused = Refused::nothing_yet();

    // when: a refusal that is gone is acknowledged
    let response = refused
        .server
        .post(&format!(
            "/refusals/{}/acknowledge",
            RefusalId::generate(GIVEN_UP)
        ))
        .await;

    // then: it is done
    response.assert_status(StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn an_id_that_is_no_refusals_is_a_bad_request() {
    // given: nothing refused
    let refused = Refused::nothing_yet();

    // when: a refusal is acted on by an id that is no refusal's
    let tried = refused.server.post("/refusals/latest/retry").await;
    let acknowledged = refused.server.post("/refusals/17/acknowledge").await;

    // then: both are bad requests
    tried.assert_status(StatusCode::BAD_REQUEST);
    acknowledged.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn whoever_follows_the_refusals_is_told_when_one_is_kept() {
    // given: someone following the refusals
    let refused = Refused::nothing_yet();
    let mut socket = refused.followed().await;

    // when: a refusal is kept
    refused.given_up_on("idea.captured").await;

    // then: they are told the refusals changed
    assert_eq!(told(&mut socket).await["event"]["name"], "REFUSALS_CHANGED");
}

#[tokio::test]
async fn acknowledging_is_told_too_with_a_newer_version() {
    // given: someone following the refusals
    let refused = Refused::nothing_yet();
    let mut socket = refused.followed().await;
    // and: a refusal kept and told
    refused.given_up_on("idea.captured").await;
    let kept = told(&mut socket).await;

    // when: it is acknowledged
    refused.acknowledged(&refused.listed().await[0].id).await;
    let acknowledged = told(&mut socket).await;

    // then: the later telling has the newer version
    assert!(acknowledged["version"].as_u64() > kept["version"].as_u64());
}

#[tokio::test]
async fn finding_and_summing_up_tell_nothing() {
    // given: someone following a refusal
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    let mut socket = refused.followed().await;

    // when: the refusals are found and summed up
    refused.listed().await;
    refused.summary().await;

    // then: nothing is told
    assert!(
        socket.silent().await,
        "only a change is worth asking again for"
    );
}
