use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use access::{AccessAuthorizer, HearsOperators, InMemoryAccess};
use axum::http::StatusCode;
use axum_test::TestServer;
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, Version};
use live::Broadcaster;
use live::testing::Subscriber;
use live_contract::ended;
use messaging::{FakePublisher, ListenerName, Message, RoutingKey};
use outbox::{InMemoryOutbox, Outbox};
use refusals_catalog::InMemoryRefusalCatalog;
use refusals_contract::{RefusalDTO, RefusalsFoundDTO, RefusalsSummaryDTO, refused};
use refusals_core::{
    GivenUp, RETRIABLE_FOR, RefusalCatalog, RefusalId, RefusalsCore, RefusalsStores,
};
use refusals_messaging::OutboxRedelivering;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};
use transactions::{InMemoryTransactions, Transactions};

use crate::TellingRefusals;

const OCCURRED: OffsetDateTime = datetime!(2026-10-08 09:00 UTC);

const GIVEN_UP: OffsetDateTime = datetime!(2026-10-08 09:01 UTC);

const ASKED: OffsetDateTime = datetime!(2026-10-08 10:00 UTC);

const CATALOGUING: &str = "catalogue-idea";

const UNWIRED: &str = "a-listener-taken-out-since";

const ADA: &str = "account_ada";

struct Refused {
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn RefusalCatalog>,
    outbox: Arc<InMemoryOutbox>,
    heard: Arc<FakePublisher>,
    refusals: RefusalsCore,
    kept: AtomicI64,
    server: TestServer,
    live: TestServer,
}

impl Refused {
    /// Where there are no accounts, so everyone may see the refusals.
    fn nothing_yet() -> Self {
        Self::seen_by(
            AccessAuthorizer::new(Arc::new(InMemoryAccess::new())).without_accounts(),
            Agent::Local,
        )
    }

    /// Where there are accounts, seen by ada, who is no operator until she is told to be one.
    fn with_accounts() -> Self {
        Self::seen_by(
            AccessAuthorizer::new(Arc::new(InMemoryAccess::new())),
            Agent::Account(AccountId::from(ADA)),
        )
    }

    fn seen_by(access: AccessAuthorizer, agent: Agent) -> Self {
        let broadcaster = Broadcaster::new();
        let transactions: Arc<dyn Transactions> = Arc::new(InMemoryTransactions::new());
        let catalog: Arc<dyn RefusalCatalog> = Arc::new(TellingRefusals::around(
            Arc::new(InMemoryRefusalCatalog::new()),
            live::Teller::new(broadcaster.clone()),
        ));
        let clock = Arc::new(FixedClock::new(ASKED));
        let heard = Arc::new(FakePublisher::default());
        let outbox = Arc::new(InMemoryOutbox::new(heard.clone(), clock.clone()));
        let refusals = RefusalsCore::new(
            RefusalsStores {
                transactions: transactions.clone(),
                catalog: catalog.clone(),
            },
            Arc::new(OutboxRedelivering::new(outbox.clone())),
            access.clone(),
            Arc::new(access),
            clock.clone(),
        );
        let server = TestServer::builder()
            .http_transport()
            .build(crate::router(refusals.clone(), clock).served_as(agent.clone()));
        let live = TestServer::builder().http_transport().build(
            live::live_socket(live::Topics::of(vec![crate::topic(
                refusals.clone(),
                broadcaster,
            )]))
            .served_as(agent),
        );

        Self {
            transactions,
            catalog,
            outbox,
            heard,
            refusals,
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

    /// What was handed on again, each as the listener it is for and the routing of what it carries.
    async fn handed_back(&self) -> Vec<(String, String)> {
        self.outbox
            .deliver(100)
            .await
            .expect("delivering should succeed");

        self.heard
            .heard()
            .iter()
            .map(|message| {
                let (listener, carried) = message
                    .redelivered()
                    .expect("only redeliveries are handed on")
                    .expect("a redelivery can be read");
                (listener.to_string(), carried.routing.to_string())
            })
            .collect()
    }

    fn routings_listed(listed: &[RefusalDTO]) -> Vec<&str> {
        listed
            .iter()
            .map(|refusal| refusal.routing.as_str())
            .collect()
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

#[tokio::test]
async fn trying_again_hands_the_message_back_to_its_listener_alone_and_forgets_it() {
    // given: two refused messages
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    refused.given_up_on("idea.retitled").await;
    let listed = refused.listed().await;
    // and: someone following the refusals
    let mut socket = refused.followed().await;

    // when: the first is tried again
    let response = refused
        .server
        .post(&format!("/refusals/{}/retry", listed[0].id))
        .await;

    // then: it is handed back to the listener that refused it
    response.assert_status(StatusCode::NO_CONTENT);
    assert_eq!(
        refused.handed_back().await,
        vec![(CATALOGUING.to_owned(), "idea.captured".to_owned())]
    );
    // and: only the other stays listed
    assert_eq!(
        Refused::routings_listed(&refused.listed().await),
        vec!["idea.retitled"]
    );
    // and: whoever follows is told
    assert_eq!(told(&mut socket).await["event"]["name"], "REFUSALS_CHANGED");
}

#[tokio::test]
async fn trying_again_what_is_gone_is_harmless() {
    // given: nothing refused
    let refused = Refused::nothing_yet();

    // when: a refusal that is gone is tried again
    let response = refused
        .server
        .post(&format!(
            "/refusals/{}/retry",
            RefusalId::generate(GIVEN_UP)
        ))
        .await;

    // then: it is done, and nothing is handed on
    response.assert_status(StatusCode::NO_CONTENT);
    assert!(refused.handed_back().await.is_empty());
}

#[tokio::test]
async fn trying_all_again_hands_back_what_the_filter_matches_oldest_first() {
    // given: two messages refused by one listener and one by another
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    refused.given_up_by(UNWIRED, "idea.retitled").await;
    refused.given_up_on("idea.dropped").await;
    // and: someone following the refusals
    let mut socket = refused.followed().await;

    // when: all of the first listener are tried again
    let response = refused
        .server
        .post("/refusals/retry")
        .json(&serde_json::json!({ "listener": CATALOGUING, "acknowledged_too": false }))
        .await;

    // then: both are handed back to it, the oldest first
    response.assert_status(StatusCode::NO_CONTENT);
    assert_eq!(
        refused.handed_back().await,
        vec![
            (CATALOGUING.to_owned(), "idea.captured".to_owned()),
            (CATALOGUING.to_owned(), "idea.dropped".to_owned()),
        ],
        "what was refused first is handled first, as it was meant to be"
    );
    // and: only the other listener's stays
    assert_eq!(
        Refused::routings_listed(&refused.listed().await),
        vec!["idea.retitled"]
    );
    // and: whoever follows is told
    assert_eq!(told(&mut socket).await["event"]["name"], "REFUSALS_CHANGED");
}

#[tokio::test]
async fn trying_all_again_leaves_what_is_too_old() {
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

    // when: all are tried again
    refused
        .server
        .post("/refusals/retry")
        .json(&serde_json::json!({ "listener": null, "acknowledged_too": false }))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: only the recent one is handed back
    assert_eq!(
        refused.handed_back().await,
        vec![(CATALOGUING.to_owned(), "idea.retitled".to_owned())]
    );
    // and: the old one stays, to be acknowledged
    assert_eq!(
        Refused::routings_listed(&refused.listed().await),
        vec!["idea.captured"]
    );
}

#[tokio::test]
async fn a_change_is_tried_again_for_thirty_days_after_it_happened_and_not_after() {
    // given: a change refused thirty days after it happened
    let refused = Refused::nothing_yet();
    refused
        .given_up_on_what_happened(CATALOGUING, "idea.captured", ASKED - RETRIABLE_FOR)
        .await;
    // and: one refused a moment later than that
    refused
        .given_up_on_what_happened(
            CATALOGUING,
            "idea.retitled",
            ASKED - RETRIABLE_FOR - Duration::seconds(1),
        )
        .await;
    let listed = refused.listed().await;

    // when: the second is tried again
    let response = refused
        .server
        .post(&format!("/refusals/{}/retry", listed[1].id))
        .await;

    // then: it is refused as too late, and nothing is handed on
    response.assert_status(StatusCode::CONFLICT);
    assert_eq!(
        response.json::<serde_json::Value>()["type"],
        refused::TOO_LATE_TO_TRY_AGAIN
    );
    assert!(refused.handed_back().await.is_empty());
    // and: it stays listed
    assert_eq!(
        refused.listed().await.len(),
        2,
        "a change refused for being too old stays listed, to be acknowledged"
    );
    // and: the first may still be tried again
    refused
        .server
        .post(&format!("/refusals/{}/retry", listed[0].id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn with_accounts_only_an_operator_sees_and_acts_on_the_refusals() {
    // given: a refused message, where there are accounts, and ada no operator
    let refused = Refused::with_accounts();
    refused.given_up_on("idea.captured").await;

    // when: she asks for the refusals and tries them all again
    let found = refused.server.get("/refusals").await;
    let tried = refused
        .server
        .post("/refusals/retry")
        .json(&serde_json::json!({ "listener": null, "acknowledged_too": false }))
        .await;

    // then: she is refused as no operator, and nothing is handed on
    found.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        found.json::<serde_json::Value>()["type"],
        refused::NOT_AN_OPERATOR
    );
    tried.assert_status(StatusCode::FORBIDDEN);
    assert!(refused.handed_back().await.is_empty());

    // when: the accounts tell that she became an operator
    refused
        .refusals
        .remember_operator(None, &AccountId::from(ADA), Version::of(2), true)
        .await
        .expect("remembering should succeed");

    // then: she sees the refusals
    assert_eq!(refused.found("/refusals").await.matching, 1);
}

#[tokio::test]
async fn with_accounts_only_an_operator_may_follow_the_refusals() {
    // given: the refusals where there are accounts, and ada no operator
    let refused = Refused::with_accounts();

    // when: she follows the refusals
    let mut socket = Subscriber::on(&refused.live).await;
    socket.subscribe("refusals", "refusals", &[]).await;

    // then: she is not let in
    assert_eq!(socket.ended().await, ended::NOT_THERE);
}

impl Refused {
    async fn rebuilt(&self, listener: &str, from: OffsetDateTime) {
        self.refusals
            .remember_rebuilt(
                None,
                &[ListenerName::parse(listener).expect("a plain name is fine")],
                from,
            )
            .await
            .expect("remembering should succeed");
    }
}

#[tokio::test]
async fn the_refusals_found_say_how_many_a_rebuild_settled_and_which() {
    // given: a change refused long ago, one before a rebuild and one after it
    let refused = Refused::nothing_yet();
    refused
        .given_up_on_what_happened(
            CATALOGUING,
            "idea.captured",
            ASKED - RETRIABLE_FOR - Duration::seconds(1),
        )
        .await;
    refused.given_up_on("idea.retitled").await;
    refused
        .given_up_on_what_happened(CATALOGUING, "idea.dropped", OCCURRED + Duration::hours(1))
        .await;
    // and: the listener's list rebuilt from half an hour after the second happened
    refused
        .rebuilt(CATALOGUING, OCCURRED + Duration::minutes(30))
        .await;

    // when: the refusals are found
    let found = refused.found("/refusals").await;

    // then: the two older ones are settled, the old one not counted as too old
    assert_eq!(found.matching, 3);
    assert_eq!(found.settled, 2);
    assert_eq!(found.too_old, 0);
    assert_eq!(
        found
            .refusals
            .iter()
            .map(|refusal| refusal.rebuilt_since)
            .collect::<Vec<_>>(),
        vec![false, true, true]
    );
}

#[tokio::test]
async fn a_rebuild_of_another_list_settles_nothing() {
    // given: a refused message
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;

    // when: another listener's list is rebuilt
    refused.rebuilt(UNWIRED, ASKED).await;

    // then: nothing is settled
    let found = refused.found("/refusals").await;
    assert_eq!(found.settled, 0);
    assert!(!found.refusals[0].rebuilt_since);
}

#[tokio::test]
async fn an_earlier_rebuild_told_late_keeps_the_later_one() {
    // given: a refused message
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    // and: its list rebuilt after it happened
    refused.rebuilt(CATALOGUING, ASKED).await;

    // when: an earlier rebuild, from before it happened, is told late
    refused
        .rebuilt(CATALOGUING, OCCURRED - Duration::hours(1))
        .await;

    // then: it is still settled
    assert_eq!(refused.found("/refusals").await.settled, 1);
}

#[tokio::test]
async fn letting_go_forgets_a_settled_refusal_and_tells_so() {
    // given: a refused message whose list was rebuilt since
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    refused.rebuilt(CATALOGUING, ASKED).await;
    let listed = refused.listed().await;
    // and: someone following the refusals
    let mut socket = refused.followed().await;

    // when: it is let go
    let response = refused
        .server
        .post(&format!("/refusals/{}/let-go", listed[0].id))
        .await;

    // then: it is gone, and nothing is handed on
    response.assert_status(StatusCode::NO_CONTENT);
    assert!(refused.listed().await.is_empty());
    assert!(refused.handed_back().await.is_empty());
    // and: whoever follows is told
    assert_eq!(told(&mut socket).await["event"]["name"], "REFUSALS_CHANGED");
}

#[tokio::test]
async fn letting_go_of_what_no_rebuild_settled_leaves_it() {
    // given: a refused message whose list was rebuilt before it happened
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    refused
        .rebuilt(CATALOGUING, OCCURRED - Duration::hours(1))
        .await;
    let listed = refused.listed().await;

    // when: it is let go
    let response = refused
        .server
        .post(&format!("/refusals/{}/let-go", listed[0].id))
        .await;

    // then: it stays, as the rebuild did not take in what it told
    response.assert_status(StatusCode::NO_CONTENT);
    assert_eq!(refused.listed().await.len(), 1);
}

#[tokio::test]
async fn letting_all_go_forgets_only_the_settled_the_filter_matches() {
    // given: two messages refused by one listener, one of them after its rebuild
    let refused = Refused::nothing_yet();
    refused.given_up_on("idea.captured").await;
    refused
        .given_up_on_what_happened(CATALOGUING, "idea.dropped", ASKED)
        .await;
    refused
        .rebuilt(CATALOGUING, OCCURRED + Duration::minutes(30))
        .await;
    // and: one refused by another listener, whose list was rebuilt too
    refused.given_up_by(UNWIRED, "idea.retitled").await;
    refused.rebuilt(UNWIRED, ASKED).await;

    // when: all of the first listener are let go
    let response = refused
        .server
        .post("/refusals/let-go")
        .json(&serde_json::json!({ "listener": CATALOGUING, "acknowledged_too": false }))
        .await;

    // then: only its settled one is gone
    response.assert_status(StatusCode::NO_CONTENT);
    assert_eq!(
        Refused::routings_listed(&refused.listed().await),
        vec!["idea.dropped", "idea.retitled"]
    );
}

#[tokio::test]
async fn with_accounts_only_an_operator_lets_go() {
    // given: a settled refusal, where there are accounts, and ada no operator
    let refused = Refused::with_accounts();
    refused.given_up_on("idea.captured").await;
    refused.rebuilt(CATALOGUING, ASKED).await;

    // when: she lets them all go
    let response = refused
        .server
        .post("/refusals/let-go")
        .json(&serde_json::json!({ "listener": null, "acknowledged_too": false }))
        .await;

    // then: she is refused as no operator
    response.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        response.json::<serde_json::Value>()["type"],
        refused::NOT_AN_OPERATOR
    );
}
