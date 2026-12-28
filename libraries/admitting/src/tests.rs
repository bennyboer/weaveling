use axum::extract::Request;
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::RETRY_AFTER;
use axum::middleware;
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{delete, get};
use axum::{Extension, Router};
use axum_test::{TestResponse, TestServer};
use eventsourcing::{AccountId, Agent, GuestId};
use serde_json::Value;

use crate::Caller::{Anyone, Guest, SignedIn};
use crate::{
    NO_GUEST_SESSION, NOT_SIGNED_IN, Recognised, RouteOptions, Routes, TOOK_TOO_LONG,
    TRY_AGAIN_AFTER_SECONDS, TimeLimit,
};

const AS: &str = "x-calling-as";

/// Recognises the caller as the header says, as the service would from its cookies.
async fn recognising(mut request: Request, next: Next) -> Response {
    let calling = request
        .headers()
        .get(AS)
        .and_then(|told| told.to_str().ok())
        .map(str::to_owned);
    match calling.as_deref() {
        Some("ada") => crate::recognise(
            &mut request,
            Recognised::SignedIn,
            Agent::Account(AccountId::from("account_ada")),
        ),
        Some("priya") => crate::recognise(
            &mut request,
            Recognised::Guest,
            Agent::Guest(GuestId::from("guest_priya")),
        ),
        _ => {}
    }

    next.run(request).await
}

async fn acting(agent: Option<Extension<Agent>>) -> String {
    match agent {
        Some(Extension(Agent::Account(account))) => account.as_str().to_owned(),
        Some(Extension(Agent::Guest(guest))) => guest.as_str().to_owned(),
        Some(Extension(_)) => "someone".to_owned(),
        None => "nobody".to_owned(),
    }
}

fn served(routes: Routes) -> TestServer {
    TestServer::new(
        Router::new()
            .merge(routes.served())
            .layer(middleware::from_fn(recognising)),
    )
}

async fn get_as(server: &TestServer, path: &str, caller: Option<&str>) -> TestResponse {
    match caller {
        Some(caller) => server.get(path).add_header(AS, caller).await,
        None => server.get(path).await,
    }
}

fn refusal(response: &TestResponse) -> String {
    response.json::<Value>()["type"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test]
async fn a_route_for_callers_signed_in_admits_them_alone() {
    // given: a route for callers signed in
    let server = served(Routes::new().route(
        "/copies",
        get(acting),
        RouteOptions {
            admitted: &[SignedIn],
            limit: TimeLimit::default(),
        },
    ));

    // when: ada, signed in, priya, a guest, and nobody call it
    let ada = get_as(&server, "/copies", Some("ada")).await;
    let priya = get_as(&server, "/copies", Some("priya")).await;
    let nobody = get_as(&server, "/copies", None).await;

    // then: ada alone gets through, acting as herself
    ada.assert_status_ok();
    ada.assert_text("account_ada");
    // and: the guest and nobody are told to sign in
    for refused in [priya, nobody] {
        refused.assert_status(StatusCode::UNAUTHORIZED);
        assert_eq!(refusal(&refused), NOT_SIGNED_IN);
    }
}

#[tokio::test]
async fn a_route_admits_whom_it_lists() {
    // given: a route for callers signed in and guests, one for guests alone, one for anyone
    let server = served(
        Routes::new()
            .route(
                "/read",
                get(acting),
                RouteOptions {
                    admitted: &[SignedIn, Guest],
                    limit: TimeLimit::default(),
                },
            )
            .route(
                "/guest",
                get(acting),
                RouteOptions {
                    admitted: &[Guest],
                    limit: TimeLimit::default(),
                },
            )
            .route(
                "/open",
                get(acting),
                RouteOptions {
                    admitted: &[Anyone],
                    limit: TimeLimit::default(),
                },
            ),
    );

    // when: each is called by ada, priya and nobody
    // then: the first lets ada and priya through, each as themselves, and tells nobody to sign in
    get_as(&server, "/read", Some("ada"))
        .await
        .assert_text("account_ada");
    get_as(&server, "/read", Some("priya"))
        .await
        .assert_text("guest_priya");
    let nobody = get_as(&server, "/read", None).await;
    nobody.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(refusal(&nobody), NOT_SIGNED_IN);
    // and: the second lets priya alone through, telling anyone else they hold no guest's session
    get_as(&server, "/guest", Some("priya"))
        .await
        .assert_status_ok();
    for caller in [Some("ada"), None] {
        let refused = get_as(&server, "/guest", caller).await;
        refused.assert_status(StatusCode::UNAUTHORIZED);
        assert_eq!(refusal(&refused), NO_GUEST_SESSION);
    }
    // and: the third lets nobody through as well, acting as nobody
    get_as(&server, "/open", None).await.assert_text("nobody");
}

#[tokio::test]
async fn one_path_admits_each_of_its_methods_as_it_says() {
    // given: a copy read by guests too, and deleted by callers signed in alone
    let server = served(
        Routes::new()
            .route(
                "/copies/{copy}",
                delete(acting),
                RouteOptions {
                    admitted: &[SignedIn],
                    limit: TimeLimit::default(),
                },
            )
            .route(
                "/copies/{copy}",
                get(acting),
                RouteOptions {
                    admitted: &[SignedIn, Guest],
                    limit: TimeLimit::default(),
                },
            ),
    );

    // when: priya, a guest, reads it and deletes it
    let read = get_as(&server, "/copies/copy_loom", Some("priya")).await;
    let deleted = server
        .delete("/copies/copy_loom")
        .add_header(AS, "priya")
        .await;

    // then: she reads it, and may not delete it
    read.assert_status_ok();
    deleted.assert_status(StatusCode::UNAUTHORIZED);
    // and: ada may delete it
    server
        .delete("/copies/copy_loom")
        .add_header(AS, "ada")
        .await
        .assert_status_ok();
}

#[tokio::test]
async fn routes_served_as_an_agent_recognise_a_guest_as_a_guest_and_anyone_else_as_signed_in() {
    // given: a route for callers signed in, served as priya, a guest, and as ada
    let routes = Routes::new().route(
        "/copies",
        get(acting),
        RouteOptions {
            admitted: &[SignedIn],
            limit: TimeLimit::default(),
        },
    );
    let as_priya = TestServer::new(
        routes
            .clone()
            .served_as(Agent::Guest(GuestId::from("guest_priya"))),
    );
    let as_ada = TestServer::new(routes.served_as(Agent::Account(AccountId::from("account_ada"))));

    // when: each calls it
    let priya = as_priya.get("/copies").await;
    let ada = as_ada.get("/copies").await;

    // then: the guest is refused, and ada gets through as herself
    priya.assert_status(StatusCode::UNAUTHORIZED);
    ada.assert_text("account_ada");
}

async fn answering_after(wait: Duration) -> &'static str {
    tokio::time::sleep(wait).await;
    "answered"
}

fn route_answering_after(wait: Duration, limit: TimeLimit) -> TestServer {
    served(Routes::new().route(
        "/slow",
        get(move || answering_after(wait)),
        RouteOptions {
            admitted: &[Anyone],
            limit,
        },
    ))
}

#[tokio::test]
async fn a_route_answering_within_its_time_limit_answers() {
    // given: a route answering well within its time limit
    let server = route_answering_after(
        Duration::from_millis(10),
        TimeLimit::Within(Duration::from_secs(5)),
    );

    // when: it is called
    let response = server.get("/slow").await;

    // then: its answer comes through
    response.assert_status_ok();
    response.assert_text("answered");
}

#[tokio::test]
async fn a_route_taking_longer_than_its_time_limit_is_answered_unavailable_to_try_again() {
    // given: a route taking longer than its time limit
    let server = route_answering_after(
        Duration::from_secs(5),
        TimeLimit::Within(Duration::from_millis(50)),
    );

    // when: it is called
    let response = server.get("/slow").await;

    // then: the caller is told it took too long and when to try again
    response.assert_status(StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(refusal(&response), TOOK_TOO_LONG);
    assert_eq!(
        response.header(RETRY_AFTER),
        TRY_AGAIN_AFTER_SECONDS.to_string()
    );
}

#[tokio::test]
async fn a_streaming_route_answers_however_long_it_takes() {
    // given: a streaming route taking longer than a short time limit would allow
    let server = route_answering_after(Duration::from_millis(300), TimeLimit::Streaming);

    // when: it is called
    let response = server.get("/slow").await;

    // then: its answer comes through
    response.assert_status_ok();
    response.assert_text("answered");
}

#[test]
fn a_route_takes_thirty_seconds_at_most_unless_it_says_otherwise() {
    // given: the usual time limit
    let usual = TimeLimit::default();

    // when: compared with thirty seconds
    let thirty = TimeLimit::Within(Duration::from_secs(30));

    // then: they are the same
    assert_eq!(usual, thirty);
}
