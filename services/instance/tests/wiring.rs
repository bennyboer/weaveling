mod mail_drop;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use accounts_core::{KeyCeremonies, TotpKey};
use authorizing::{Act, Authorizer};
use axum::Router;
use axum::body;
use axum::body::Body;
use axum::http::header::{ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING};
use axum::http::{HeaderName, Request, StatusCode};
use axum_test::{TestServer, WsMessage};
use clock::{Clock, FixedClock, SystemClock};
use eventsourcing::Agent;
use limits::{RateLimit, Share, SharedRateLimit, TriesLimit};
use live_contract::SESSION_ENDED;
use outbox::Cadence;
use serde_json::{Value, json};
use time::OffsetDateTime;
use tower::ServiceExt;
use weaveling_instance::{
    Accounts, Adapters, AssetSettings, CLIENT_BUILD, CLIENT_BUILT_AT, CLIENT_PAGE, CODES, Carried,
    InstanceLimits, InstanceTries, MailLimit, Mailing, NOTICES, Relays, Secrets, ServedClient,
    SignUp, Storage,
};

async fn an_app() -> Router {
    weaveling_instance::app(Adapters::in_memory(Accounts::Off, Arc::new(SystemClock)).await)
}

async fn get(path: &str) -> (StatusCode, String) {
    reply(
        Request::builder()
            .uri(path)
            .body(Body::empty())
            .expect("should build the request"),
    )
    .await
}

async fn post_json(path: &str, body: &str) -> (StatusCode, String) {
    reply(
        Request::builder()
            .method("POST")
            .uri(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_owned()))
            .expect("should build the request"),
    )
    .await
}

/// Whether a feature itself answered, refusing a project it never heard was started, rather than no route at all.
fn refused_by_the_feature(status: StatusCode, body: &str) -> bool {
    status == StatusCode::NOT_FOUND && body.contains("there is no such project")
}

async fn reply(request: Request<Body>) -> (StatusCode, String) {
    let response = an_app()
        .await
        .oneshot(request)
        .await
        .expect("the app should respond");
    let status = response.status();
    let body = body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body should be readable");

    (status, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn the_metrics_route_renders_what_was_counted_in_prometheus_text() {
    // given: a recorder of its own, on which something was counted twice
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let counted = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        metrics::counter!("weaveling_wiring_checked_total", "part" => "metrics").increment(2);
    });
    let server = TestServer::new(weaveling_instance::serving_the_metrics(counted));

    // when: Prometheus asks for the metrics
    let answered = server.get("/metrics").await;

    // then: they come as Prometheus text, with the count and its label
    answered.assert_status_ok();
    assert!(
        answered
            .header("content-type")
            .to_str()
            .expect("a plain header")
            .starts_with("text/plain; version=0.0.4")
    );
    let text = answered.text();
    assert!(
        text.contains("weaveling_wiring_checked_total{part=\"metrics\"} 2"),
        "{text}"
    );
}

#[tokio::test]
async fn the_health_check_answers_ok() {
    // when: the health check is asked
    let (status, body) = get("/api/service/health").await;

    // then: it answers ok
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "ok");
}

#[tokio::test]
async fn an_instance_keeping_its_work_in_memory_is_ready_at_once() {
    // when: the instance is asked whether it is ready
    let (status, body) = get("/api/service/ready").await;

    // then: it is, as it needs nothing outside itself
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "ready");
}

#[tokio::test]
async fn a_request_carrying_more_than_a_mebibyte_is_refused_as_too_large() {
    // given: a project's name longer than a mebibyte
    let name = "a".repeat(assembly::LARGEST_REQUEST);

    // when: a project is started by that name
    let (status, body) = post_json("/api/projects", &format!(r#"{{"name":"{name}"}}"#)).await;

    // then: it is refused before anything reads it, as a problem like any other refusal
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let problem: Value = serde_json::from_str(&body).expect("a problem is JSON");
    assert_eq!(problem["type"], assembly::REQUEST_TOO_LARGE);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_carrying_more_than_the_operator_allows_is_refused_as_too_large() {
    // given: an instance letting a request carry a kibibyte at most
    let drop = std::env::temp_dir().join(format!(
        "weaveling-largest-request-mail-drop-{}",
        std::process::id()
    ));
    let adapters = Adapters::keeping_assets(
        Storage::InMemory(None),
        Carried::InTheDatabase,
        Accounts::Off,
        Mailing::Dropped { into: drop }
            .mailer()
            .expect("a drop needs nothing more"),
        None,
        MailLimit::default(),
        InstanceLimits {
            largest_request: 1024,
            ..InstanceLimits::default()
        },
        AssetSettings::default().keeping(Accounts::Off),
        Secrets::drawn(),
        Arc::new(SystemClock),
    )
    .await
    .expect("nothing kept in memory needs preparing");
    let name = "a".repeat(2048);

    // when: a project is started by a name of two kibibytes
    let response = weaveling_instance::app(adapters)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/projects")
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"name":"{name}"}}"#)))
                .expect("should build the request"),
        )
        .await
        .expect("the app should respond");

    // then: it is refused as too large, saying how much a request may carry here
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let body = body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body should be readable");
    let problem: Value = serde_json::from_slice(&body).expect("a problem is JSON");
    assert_eq!(problem["type"], assembly::REQUEST_TOO_LARGE);
    assert!(
        problem["detail"]
            .as_str()
            .is_some_and(|detail| detail.contains("1024 bytes")),
        "{problem}"
    );
}

#[tokio::test]
async fn the_projects_feature_is_mounted_under_api() {
    // when: the projects are listed under api
    let (status, body) = get("/api/projects").await;

    // then: an empty list is answered
    assert_eq!(status, StatusCode::OK, "body was {body}");
    assert_eq!(body, "[]");
}

fn a_built_client() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "weaveling-app-client-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_nanos()
    ));
    fs::create_dir_all(dir.join("pkg")).expect("the folder should be made");
    fs::write(
        dir.join("page.html"),
        "<html><head><title>Weaveling</title></head><body></body></html>",
    )
    .expect("the page should be written");
    fs::write(dir.join("pkg/weaveling.js"), "export default 1;").expect("a file should be written");

    dir
}

async fn handed_out(client: ServedClient, path: &str) -> (StatusCode, String) {
    let response = weaveling_instance::serving_the_client(an_app().await, client)
        .oneshot(
            Request::builder()
                .uri(path)
                .body(Body::empty())
                .expect("should build the request"),
        )
        .await
        .expect("the app should respond");
    let status = response.status();
    let body = body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the body should be readable");

    (status, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn the_client_is_handed_out_beside_the_api_its_page_at_every_address_of_its_own() {
    // given: a built client, handed out by the server
    let client = ServedClient {
        dir: a_built_client(),
        page: CLIENT_PAGE,
        changes_told_at: None,
    };

    // expect: its files are handed out as built
    assert_eq!(
        handed_out(client.clone(), "/pkg/weaveling.js").await,
        (StatusCode::OK, "export default 1;".to_owned())
    );
    // and: its page at the root and at any address of the client's own, unchanged
    for address in ["/", "/projects/a-book/write", "/account/security"] {
        let (status, page) = handed_out(client.clone(), address).await;
        assert_eq!(status, StatusCode::OK, "{address}");
        assert!(page.contains("<title>Weaveling</title>"), "{address}");
        assert!(!page.contains("<script>"), "{address}");
    }
    // and: the api still answers, and an address under it that is none stays not found
    assert_eq!(
        handed_out(client.clone(), "/api/service/health").await,
        (StatusCode::OK, "ok".to_owned())
    );
    assert_eq!(
        handed_out(client, "/api/no-such-thing").await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn an_address_no_file_could_have_is_answered_with_the_page_too() {
    // given: a built client, handed out by the server
    let client = ServedClient {
        dir: a_built_client(),
        page: CLIENT_PAGE,
        changes_told_at: None,
    };

    // expect: an address with a part longer than any file name gets the page, as any other address does
    for address in [
        format!("/{}", "a".repeat(300)),
        format!("/pkg/{}.js", "b".repeat(300)),
        format!("/{}", "c/".repeat(3000)),
    ] {
        let (status, page) = handed_out(client.clone(), &address).await;
        assert_eq!(status, StatusCode::OK, "{} bytes", address.len());
        assert!(
            page.contains("<title>Weaveling</title>"),
            "{} bytes",
            address.len()
        );
    }
}

#[tokio::test]
async fn a_named_build_is_handed_out_under_its_name_and_its_page_loads_it_from_there() {
    // given: a built client that names its build
    let dir = a_built_client();
    fs::write(
        dir.join(CLIENT_PAGE),
        "<html><head><title>Weaveling</title>\
         <link rel=\"stylesheet\" href=\"/pkg/weaveling.css\" />\
         <script src=\"/theme.js\"></script>\
         <script type=\"module\" src=\"/start.js\"></script></head></html>",
    )
    .expect("the page should be written");
    fs::write(dir.join(CLIENT_BUILD), "0a1b2c3d\n").expect("the build should be named");
    fs::write(dir.join(CLIENT_BUILT_AT), "1767000000\n").expect("the build should be dated");
    let client = ServedClient {
        dir,
        page: CLIENT_PAGE,
        changes_told_at: None,
    };

    // when: the page is asked for
    let (status, page) = handed_out(client.clone(), "/projects/a-book/write").await;

    // then: it loads the client's files from the folder of its build
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("href=\"/b/0a1b2c3d/pkg/weaveling.css\""),
        "{page}"
    );
    assert!(page.contains("src=\"/b/0a1b2c3d/start.js\""), "{page}");
    // and: what is no file of the build stays where it is
    assert!(page.contains("src=\"/theme.js\""), "{page}");
    // and: it names its build, and when it was made, once and inside its head
    let named =
        "<meta name=\"weaveling-build\" content=\"0a1b2c3d\" data-built-at=\"1767000000\" />";
    assert_eq!(page.matches(named).count(), 1, "{page}");
    assert!(page.find(named) < page.find("</head>"), "{page}");
    // and: the build's files are handed out there, and still at their own addresses
    for address in ["/b/0a1b2c3d/pkg/weaveling.js", "/pkg/weaveling.js"] {
        assert_eq!(
            handed_out(client.clone(), address).await,
            (StatusCode::OK, "export default 1;".to_owned()),
            "{address}"
        );
    }
    // and: a file the build lacks, another build, or a name too long is not found, not the page
    for address in [
        "/b/0a1b2c3d/pkg/missing.js".to_owned(),
        "/b/ffff/pkg/weaveling.js".to_owned(),
        "/b/".to_owned(),
        format!("/b/0a1b2c3d/{}.js", "d".repeat(300)),
    ] {
        assert_eq!(
            handed_out(client.clone(), &address).await.0,
            StatusCode::NOT_FOUND,
            "{address}"
        );
    }
}

#[tokio::test]
async fn a_build_that_does_not_say_when_it_was_made_is_not_named() {
    // given: a built client that names its build, but not when it was made
    let dir = a_built_client();
    fs::write(
        dir.join(CLIENT_PAGE),
        "<html><head><title>Weaveling</title><script type=\"module\" src=\"/start.js\"></script></head></html>",
    )
    .expect("the page should be written");
    fs::write(dir.join(CLIENT_BUILD), "0a1b2c3d\n").expect("the build should be named");
    fs::write(dir.join(CLIENT_BUILT_AT), "yesterday").expect("the build should be dated");
    let client = ServedClient {
        dir,
        page: CLIENT_PAGE,
        changes_told_at: None,
    };

    // when: the page is asked for
    let (_, page) = handed_out(client.clone(), "/").await;

    // then: it is handed out unchanged, naming no build
    assert!(page.contains("src=\"/start.js\""), "{page}");
    assert!(!page.contains("weaveling-build"), "{page}");
    // and: nothing is handed out under /b/
    assert_eq!(
        handed_out(client, "/b/0a1b2c3d/pkg/weaveling.js").await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_live_socket_is_greeted_with_the_build_handed_out() {
    // given: a server handing out a client with a named build
    let dir = a_built_client();
    fs::write(dir.join(CLIENT_BUILD), "0a1b2c3d\n").expect("the build should be named");
    fs::write(dir.join(CLIENT_BUILT_AT), "1767000000\n").expect("the build should be dated");
    let client = ServedClient {
        dir,
        page: CLIENT_PAGE,
        changes_told_at: None,
    };
    let build = weaveling_instance::served_build(&client).expect("the build should be served");
    let adapters = Adapters::in_memory(Accounts::Off, Arc::new(SystemClock))
        .await
        .greeting_with(build);
    let server = TestServer::builder()
        .http_transport()
        .build(weaveling_instance::app(adapters));

    // when: the live socket opens
    let mut live = server
        .get_websocket("/api/live")
        .await
        .into_websocket()
        .await;

    // then: it is greeted with that build first
    assert_eq!(
        live.receive_json::<Value>().await,
        json!({ "told": "greeting", "build": "0a1b2c3d", "built_at": 1_767_000_000 })
    );
}

#[tokio::test]
async fn without_a_named_build_the_page_loads_the_files_at_their_own_addresses() {
    // given: a built client whose build name is not safe to write into an address
    let dir = a_built_client();
    fs::write(
        dir.join(CLIENT_PAGE),
        "<html><head><title>Weaveling</title><script type=\"module\" src=\"/start.js\"></script></head></html>",
    )
    .expect("the page should be written");
    fs::write(dir.join(CLIENT_BUILD), "\"><script>").expect("the build should be named");
    let client = ServedClient {
        dir,
        page: CLIENT_PAGE,
        changes_told_at: None,
    };

    // when: the page is asked for
    let (_, page) = handed_out(client.clone(), "/").await;

    // then: it is handed out unchanged
    assert!(page.contains("src=\"/start.js\""), "{page}");
    // and: nothing is handed out under /b/
    assert_eq!(
        handed_out(client, "/b/pkg/weaveling.js").await.0,
        StatusCode::NOT_FOUND
    );
}

/// What the server hands out for an address, asked by a browser that takes these encodings, if any.
async fn handed_out_encoded(
    client: ServedClient,
    path: &str,
    accepted: Option<&str>,
) -> axum::response::Response {
    let mut asked = Request::builder().uri(path);
    if let Some(accepted) = accepted {
        asked = asked.header(ACCEPT_ENCODING, accepted);
    }

    weaveling_instance::serving_the_client(an_app().await, client)
        .oneshot(asked.body(Body::empty()).expect("should build the request"))
        .await
        .expect("the app should respond")
}

fn header(handed: &axum::response::Response, name: HeaderName) -> Option<&str> {
    handed
        .headers()
        .get(name)
        .map(|value| value.to_str().expect("a plain header"))
}

#[tokio::test]
async fn a_file_of_the_client_is_handed_out_compressed_where_taken_and_asked_again_before_use() {
    // given: a built client, with a brotli copy beside one of its files
    let client = ServedClient {
        dir: a_built_client(),
        page: CLIENT_PAGE,
        changes_told_at: None,
    };
    fs::write(client.dir.join("pkg/weaveling.js.br"), "brotli bytes")
        .expect("the copy should be written");

    // when: the file is asked for by a browser that takes brotli
    let compressed =
        handed_out_encoded(client.clone(), "/pkg/weaveling.js", Some("br, gzip")).await;

    // then: its brotli copy is handed out, said to be brotli
    assert_eq!(header(&compressed, CONTENT_ENCODING), Some("br"));
    let body = body::to_bytes(compressed.into_body(), usize::MAX)
        .await
        .expect("the body should be readable");
    assert_eq!(&body[..], b"brotli bytes");

    // when: it is asked for by a browser that takes none
    let plain = handed_out_encoded(client.clone(), "/pkg/weaveling.js", None).await;

    // then: it is handed out as built
    assert_eq!(header(&plain, CONTENT_ENCODING), None);
    // and: the file and the page are both to be asked for again before they are used
    assert_eq!(header(&plain, CACHE_CONTROL), Some("no-cache"));
    let page = handed_out_encoded(client, "/projects/a-book/write", None).await;
    assert_eq!(header(&page, CACHE_CONTROL), Some("no-cache"));
}

#[tokio::test]
async fn an_answer_of_the_api_is_compressed_where_the_browser_takes_it() {
    // given: a project made, on the server beside the client
    let served = weaveling_instance::serving_the_client(
        an_app().await,
        ServedClient {
            dir: a_built_client(),
            page: CLIENT_PAGE,
            changes_told_at: None,
        },
    );
    let made = served
        .clone()
        .oneshot(
            Request::post("/api/projects")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "name": "The Loom" }).to_string()))
                .expect("should build the request"),
        )
        .await
        .expect("the app should respond");
    assert_eq!(made.status(), StatusCode::CREATED);
    let made: Value = serde_json::from_slice(
        &body::to_bytes(made.into_body(), usize::MAX)
            .await
            .expect("the body should be readable"),
    )
    .expect("a project is told as json");
    let id = made["id"].as_str().expect("a project has an id").to_owned();

    // when: the project is asked for by a browser that takes gzip
    let asked = served
        .oneshot(
            Request::get(format!("/api/projects/{id}"))
                .header(ACCEPT_ENCODING, "gzip")
                .body(Body::empty())
                .expect("should build the request"),
        )
        .await
        .expect("the app should respond");

    // then: it is compressed with gzip
    assert_eq!(asked.status(), StatusCode::OK);
    assert_eq!(header(&asked, CONTENT_ENCODING), Some("gzip"));
    // and: it is not told to be asked again, as that is the client's files' rule alone
    assert_eq!(header(&asked, CACHE_CONTROL), None);
}

#[tokio::test]
async fn while_cargo_leptos_watches_the_page_reloads_on_changes() {
    // given: a built client, handed out while cargo-leptos watches
    let client = client_reloading();

    // when: the page is asked for
    let (status, page) = handed_out(client, "/outline").await;

    // then: it listens for changes on the port told
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("data-port=\"3001\""), "{page}");
    // and: the script listening is handed out as a file of its own, as the page runs no script written into it
    let (status, script) = handed_out(client_reloading(), "/live-reload.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(script.contains("live_reload"), "{script}");
}

fn client_reloading() -> ServedClient {
    ServedClient {
        dir: a_built_client(),
        page: CLIENT_PAGE,
        changes_told_at: Some(3001),
    }
}

#[tokio::test]
async fn an_address_under_the_api_that_is_none_is_not_found() {
    // when: an address under the api that answers nothing is asked
    let (status, _) = get("/api/no-such-thing").await;

    // then: it is not found
    assert_eq!(status, StatusCode::NOT_FOUND);
}

async fn signing_up(accounts: Accounts) -> StatusCode {
    let server = TestServer::new(weaveling_instance::app(
        Adapters::in_memory(accounts, Arc::new(SystemClock)).await,
    ));

    server
        .post("/api/accounts")
        .json(&json!({ "email": "ada@example.com", "name": "Ada", "password": "correct horse battery" }))
        .await
        .status_code()
}

#[tokio::test]
async fn the_service_says_whether_it_keeps_accounts_and_who_may_sign_up() {
    // given: a server for each setting of accounts and signing up
    for (accounts, sign_up, said) in [
        (
            Accounts::On,
            SignUp::Open,
            json!({ "accounts": {
                "sign_up": "open",
                "can_set_up_totp": false,
                "can_add_keys": false,
            } }),
        ),
        (
            Accounts::On,
            SignUp::ByInvitation,
            json!({ "accounts": {
                "sign_up": "invitation",
                "can_set_up_totp": false,
                "can_add_keys": false,
            } }),
        ),
        (
            Accounts::Off,
            SignUp::ByInvitation,
            json!({ "accounts": null }),
        ),
    ] {
        let server = TestServer::new(weaveling_instance::app(
            Adapters::in_memory(accounts, Arc::new(SystemClock))
                .await
                .signing_up(sign_up),
        ));

        // when: its mode is asked
        let answered = server.get("/api/service/mode").await;

        // then: it says whether it keeps accounts and who may sign up
        answered.assert_status_ok();
        assert_eq!(
            answered.json::<Value>(),
            said,
            "without accounts nobody signs up, so the way in is not told"
        );
    }
}

#[tokio::test]
async fn the_service_says_whether_totp_can_be_set_up_and_keys_added() {
    // given: a server holding a TOTP key and told where it is served
    let server = TestServer::new(weaveling_instance::app(
        Adapters::in_memory(Accounts::On, Arc::new(SystemClock))
            .await
            .sealing_totp_secrets(
                TotpKey::from_hex(
                    "7e57000000000000000000000000000000000000000000000000000000007e57",
                )
                .expect("a test key"),
            )
            .holding_key_ceremonies(
                KeyCeremonies::serving_at("https://weaveling.example.com").expect("a public URL"),
            ),
    ));

    // when: its mode is asked
    let answered = server.get("/api/service/mode").await;

    // then: it says both can be done
    answered.assert_status_ok();
    let accounts = &answered.json::<Value>()["accounts"];
    assert_eq!(accounts["can_set_up_totp"], true);
    assert_eq!(accounts["can_add_keys"], true);
}

#[tokio::test]
async fn a_server_signing_up_by_invitation_refuses_a_plain_sign_up_and_takes_links() {
    // given: a server signing up by invitation
    let server = TestServer::new(weaveling_instance::app(
        Adapters::in_memory(Accounts::On, Arc::new(SystemClock))
            .await
            .signing_up(SignUp::ByInvitation),
    ));

    // when: one signs up plainly and one by a link
    let plain = server
        .post("/api/accounts")
        .json(&json!({ "email": "ada@example.com", "name": "Ada", "password": "correct horse battery" }))
        .await;
    let by_link = server
        .post("/api/accounts/by-invitation")
        .json(&json!({ "token": "a token nobody was given", "name": "Ada", "password": "correct horse battery" }))
        .await;

    // then: the plain sign up is refused
    plain.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        plain.json::<Value>()["type"],
        "signing-up-by-invitation-only"
    );
    // and: a link is weighed for itself
    by_link.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        by_link.json::<Value>()["type"],
        "invitation-invalid",
        "the way in by a link stands open, and only a link of its own lets anyone through"
    );
}

#[tokio::test]
async fn unless_told_otherwise_anyone_may_sign_up() {
    // given: a server with accounts told nothing about signing up
    let server = TestServer::new(weaveling_instance::app(
        Adapters::in_memory(Accounts::On, Arc::new(SystemClock)).await,
    ));

    // then: anyone may sign up
    assert_eq!(
        server.get("/api/service/mode").await.json::<Value>()["accounts"]["sign_up"],
        "open"
    );
}

#[tokio::test]
async fn with_accounts_on_the_work_waits_behind_signing_in() {
    // given: a server with accounts
    let server = TestServer::new(weaveling_instance::app(
        Adapters::in_memory(Accounts::On, Arc::new(SystemClock)).await,
    ));

    // when: the work is asked for without signing in
    let refused = server.get("/api/projects").await;
    // then: it is refused as not signed in
    refused.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(refused.json::<Value>()["type"], "not-signed-in");
    // and: the health check still answers
    server
        .get("/api/service/health")
        .await
        .assert_status(StatusCode::OK);
    // and: neither the session nor the notifications answer
    server
        .get("/api/sessions/current")
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    server
        .get("/api/notifications?channel=bell")
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn with_accounts_on_becoming_the_operator_waits_behind_signing_in_too() {
    // given: a server with accounts
    let server = TestServer::new(weaveling_instance::app(
        Adapters::in_memory(Accounts::On, Arc::new(SystemClock)).await,
    ));

    // when: one asks to become the operator without signing in
    let refused = server
        .post("/api/operators")
        .json(&json!({ "code": "a guess" }))
        .await;

    // then: it is refused as not signed in
    refused.assert_status(StatusCode::UNAUTHORIZED);
    assert_eq!(refused.json::<Value>()["type"], "not-signed-in");
}

#[tokio::test]
async fn a_code_is_drawn_at_start_only_where_accounts_are_on() {
    // given: a service with accounts and one without
    let on = Adapters::in_memory(Accounts::On, Arc::new(SystemClock)).await;
    let off = Adapters::in_memory(Accounts::Off, Arc::new(SystemClock)).await;

    // then: only the one with accounts draws a code
    assert!(
        on.draw_operator_code()
            .await
            .expect("drawing should succeed")
            .is_some(),
        "a server with accounts and nobody appointed needs a way to an operator"
    );
    assert!(
        off.draw_operator_code()
            .await
            .expect("there is nothing to draw")
            .is_none(),
        "in local mode there is nobody to make an operator"
    );
}

#[tokio::test]
async fn with_accounts_off_the_work_is_done_by_the_one_local_person() {
    // given: a server without accounts
    let server = TestServer::new(weaveling_instance::app(
        Adapters::in_memory(Accounts::Off, Arc::new(SystemClock)).await,
    ));

    // then: the work answers
    server
        .get("/api/projects")
        .await
        .assert_status(StatusCode::OK);
    // and: there are no notifications
    server
        .get("/api/notifications?channel=bell")
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn sign_ups_are_taken_only_where_accounts_are_on() {
    // expect: a sign up is taken only where accounts are on
    assert_eq!(signing_up(Accounts::On).await, StatusCode::ACCEPTED);
    assert_eq!(
        signing_up(Accounts::Off).await,
        StatusCode::NOT_FOUND,
        "whether there are accounts is said by the setting, not by where the work is kept"
    );
}

#[tokio::test]
async fn feature_routes_are_not_reachable_outside_the_api_prefix() {
    // when: a feature is asked for outside the api prefix
    let (status, _) = get("/projects").await;

    // then: it is not found
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_unknown_path_answers_404() {
    // when: an unknown path is asked for
    let (status, _) = get("/api/nope").await;

    // then: it is not found
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_scenes_feature_is_mounted_under_api() {
    // when: a scene is started under api, in a project never started
    let (status, body) = post_json("/api/scenes", r#"{"project":"project_1"}"#).await;

    // then: the scenes themselves refuse it
    assert!(refused_by_the_feature(status, &body), "{status}: {body}");
}

#[tokio::test]
async fn the_refusals_are_a_feature_of_their_own() {
    // when: the refusals are listed
    let (status, body) = get("/api/refusals").await;

    // then: nothing found is answered
    assert_eq!(status, StatusCode::OK, "body was {body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).expect("the refusals found are json")["matching"],
        0
    );
}

#[tokio::test]
async fn there_is_no_socket_for_one_scene_any_more() {
    // when: a socket for one scene is asked for
    let (status, _) = get("/api/scenes/sync/weaveling").await;

    // then: it is not found
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "every scene travels on the one socket at /api/scenes/sync"
    );
}

#[tokio::test]
async fn the_one_socket_is_under_api() {
    // when: the one socket is asked for without a socket
    let (status, body) = get("/api/live").await;

    // then: it asks for an upgrade
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body.contains("upgrade"),
        "the live channel refuses a request that is not a socket: {body}"
    );
}

#[tokio::test]
async fn the_socket_is_found_under_the_feature_it_belongs_to() {
    // when: a socket is asked for outside its feature
    let (status, _) = get("/api/sync").await;

    // then: it is not found
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "every route starts with its feature, the scenes' socket too"
    );
}

#[tokio::test]
async fn the_two_features_do_not_shadow_each_other() {
    // when: the projects are listed and a scene started in a project never started
    let (projects, _) = get("/api/projects").await;
    let (scenes, body) = post_json("/api/scenes", r#"{"project":"project_1"}"#).await;

    // then: each answers
    assert_eq!(projects, StatusCode::OK);
    assert!(refused_by_the_feature(scenes, &body), "{scenes}: {body}");
}

#[tokio::test]
async fn the_ideas_feature_is_mounted_under_api() {
    // when: an idea is captured under api, in a project never started
    let (status, body) = post_json(
        "/api/ideas",
        r#"{"project":"project_1","title":"The Loom"}"#,
    )
    .await;

    // then: the ideas themselves refuse it
    assert!(refused_by_the_feature(status, &body), "{status}: {body}");
}

#[tokio::test]
async fn the_ideas_listing_is_mounted_under_api() {
    // when: the ideas of a project never started are listed under api
    let (status, body) = get("/api/ideas?project=project_1").await;

    // then: the ideas themselves refuse it
    assert!(refused_by_the_feature(status, &body), "{status}: {body}");
}

#[tokio::test]
async fn every_feature_answers_without_shadowing_the_others() {
    // when: each feature is asked, about a project never started
    let (projects, _) = get("/api/projects").await;
    let (scenes, told_by_scenes) = post_json("/api/scenes", r#"{"project":"project_1"}"#).await;
    let (ideas, told_by_ideas) = get("/api/ideas?project=project_1").await;

    // then: each answers
    assert_eq!(projects, StatusCode::OK);
    assert!(
        refused_by_the_feature(scenes, &told_by_scenes),
        "{told_by_scenes}"
    );
    assert!(
        refused_by_the_feature(ideas, &told_by_ideas),
        "{told_by_ideas}"
    );
}

#[tokio::test]
async fn the_live_scenes_are_settled_before_the_service_stops() {
    // given: a service in memory
    let adapters = Adapters::in_memory(Accounts::Off, Arc::new(SystemClock)).await;

    // then: its live scenes are settled before it stops
    assert_eq!(
        adapters.settling().len(),
        1,
        "scenes holds edits and counts in memory, and stopping without settling them loses them"
    );
}

#[tokio::test]
async fn the_socket_for_many_scenes_is_mounted_under_api() {
    // when: the socket for many scenes is asked for without a socket
    let (status, body) = get("/api/scenes/sync").await;

    // then: it asks for an upgrade
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body.contains("upgrade"),
        "the socket itself refuses a request that is not a socket, rather than a scene route          reading `sync` as a scene's id: {body}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn in_memory_a_captured_idea_travels_all_the_way_to_its_catalog() {
    // given: a project on a relayed server in memory
    let adapters = Adapters::in_memory(Accounts::Off, Arc::new(SystemClock)).await;
    let relays = Relays::started(
        adapters.outboxes(),
        |stopped| adapters.consuming().run(stopped),
        Cadence {
            deliver_every: Duration::from_millis(10),
            ..Cadence::default()
        },
    );
    let server = TestServer::new(weaveling_instance::app(adapters));
    let project = server
        .post("/api/projects")
        .json(&json!({ "name": "Kept in mind" }))
        .await
        .json::<Value>()["id"]
        .as_str()
        .expect("a project is made with an id")
        .to_owned();

    // when: an idea is captured in it, once the ideas have heard it was started
    let mut captured = StatusCode::NOT_FOUND;
    for _ in 0..1_000 {
        captured = server
            .post("/api/ideas")
            .json(&json!({ "project": project, "title": "A girl in a wood" }))
            .await
            .status_code();
        if captured != StatusCode::NOT_FOUND {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(captured, StatusCode::CREATED);

    // then: it reaches the catalog of ideas
    let mut listed = Value::Null;
    for _ in 0..1_000 {
        listed = server
            .get(&format!("/api/ideas?project={project}"))
            .await
            .json::<Value>()["ideas"]
            .clone();
        if listed.as_array().is_some_and(|ideas| !ideas.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        listed[0]["title"], "A girl in a wood",
        "in memory too, the catalog only hears of an idea through the outbox and its relay"
    );

    relays.stop().await;
}

#[tokio::test]
async fn a_server_with_a_mail_drop_leaves_each_code_there() {
    // given: a server with accounts mailing into a drop
    let drop = std::env::temp_dir().join(format!("weaveling-app-mail-drop-{}", std::process::id()));
    let _gone = fs::remove_dir_all(&drop);
    let mailing = Mailing::Dropped { into: drop.clone() };
    let server = TestServer::new(weaveling_instance::app(
        Adapters::assembled(
            Storage::InMemory(None),
            Accounts::On,
            mailing.mailer().expect("a drop needs nothing more"),
            None,
            MailLimit::default(),
            Secrets::drawn(),
            Arc::new(SystemClock),
        )
        .await
        .expect("nothing kept in memory needs preparing"),
    ));

    // when: an address signs up
    server
        .post("/api/accounts")
        .json(&json!({ "email": "ada@example.com", "name": "Ada", "password": "correct horse battery" }))
        .await
        .assert_status(StatusCode::ACCEPTED);

    // then: one mail with a code is left there for it
    let dropped: Vec<Value> = fs::read_dir(&drop)
        .expect("the drop should have been made")
        .map(|entry| {
            serde_json::from_slice(&fs::read(entry.expect("an entry").path()).expect("readable"))
                .expect("a mail as JSON")
        })
        .collect();
    assert_eq!(dropped.len(), 1);
    assert_eq!(dropped[0]["to"], "ada@example.com");
    assert!(
        dropped[0]["body"].as_str().is_some_and(|body| body
            .split_whitespace()
            .any(|word| word.len() == 6 && word.bytes().all(|digit| digit.is_ascii_digit()))),
        "{}",
        dropped[0]
    );
    let _gone = fs::remove_dir_all(&drop);
}

struct OperatorSignedIn {
    server: TestServer,
    relays: Relays,
    drop: PathBuf,
    authorizer: Arc<dyn Authorizer>,
}

impl OperatorSignedIn {
    async fn end(self) {
        self.relays.stop().await;
        let _gone = fs::remove_dir_all(&self.drop);
    }
}

async fn an_operator_signed_in_on_a_server(named: &str) -> OperatorSignedIn {
    an_operator_signed_in_on_a_server_signing_up(named, SignUp::Open).await
}

async fn an_operator_signed_in_on_a_server_signing_up(
    named: &str,
    sign_up: SignUp,
) -> OperatorSignedIn {
    an_operator_signed_in_on_a_server_mailing_at_most(
        named,
        sign_up,
        MailLimit::default(),
        Arc::new(SystemClock),
    )
    .await
}

async fn an_operator_signed_in_on_a_server_mailing_at_most(
    named: &str,
    sign_up: SignUp,
    mail_limit: MailLimit,
    clock: Arc<dyn Clock>,
) -> OperatorSignedIn {
    let drop = std::env::temp_dir().join(format!(
        "weaveling-{named}-mail-drop-{}",
        std::process::id()
    ));
    let _gone = fs::remove_dir_all(&drop);
    let adapters = Adapters::assembled(
        Storage::InMemory(None),
        Accounts::On,
        Mailing::Dropped { into: drop.clone() }
            .mailer()
            .expect("a drop needs nothing more"),
        Some("https://weaveling.example.com".to_owned()),
        mail_limit,
        Secrets::drawn(),
        clock,
    )
    .await
    .expect("nothing kept in memory needs preparing")
    .signing_up(sign_up);

    an_operator_signed_in_on(drop, adapters).await
}

/// Ada signed up, signed in and appointed the operator, on a server assembled from the adapters,
/// her code mailed into the drop given.
async fn an_operator_signed_in_on(drop: PathBuf, adapters: Adapters) -> OperatorSignedIn {
    let operator_code = adapters
        .draw_operator_code()
        .await
        .expect("drawing should succeed")
        .expect("with nobody appointed a code is drawn");
    let relays = Relays::started(
        adapters.outboxes(),
        |stopped| adapters.consuming().run(stopped),
        Cadence {
            deliver_every: Duration::from_millis(10),
            ..Cadence::default()
        },
    );
    let authorizer = adapters.authorizer();
    let server = TestServer::builder()
        .http_transport()
        .save_cookies()
        .build(weaveling_instance::app(adapters));
    server
        .post("/api/accounts")
        .json(&json!({ "email": "ada@example.com", "name": "Ada", "password": "correct horse battery", "operator_code": operator_code.as_str() }))
        .await
        .assert_status(StatusCode::ACCEPTED);
    server
        .post("/api/accounts/verification")
        .json(&json!({ "email": "ada@example.com", "code": mail_drop::code_dropped_for(&drop, "ada@example.com") }))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    server
        .post("/api/sessions")
        .json(&json!({ "email": "ada@example.com", "password": "correct horse battery" }))
        .await
        .assert_status_ok();
    server
        .post("/api/operators")
        .json(&json!({ "code": operator_code.as_str() }))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    OperatorSignedIn {
        server,
        relays,
        drop,
        authorizer,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_signing_up_by_invitation_gets_its_first_operator_by_the_logged_code() {
    // given: an operator signed in on a server signing up by invitation
    let signed_in =
        an_operator_signed_in_on_a_server_signing_up("first-operator", SignUp::ByInvitation).await;

    // when: who is signed in is asked
    let told: Value = signed_in.server.get("/api/sessions/current").await.json();

    // then: she is told who she is, an operator
    assert_eq!(told["operator"], true);
    // and: nothing about whether the instance wants an operator
    assert!(told.get("operator_wanted").is_none(), "{told}");
    // and: an operator code signs nobody up, refused as a wrong code
    let refused = signed_in
        .server
        .post("/api/accounts")
        .do_not_save_cookies()
        .json(&json!({ "email": "grace@example.com", "name": "Grace", "password": "another long password", "operator_code": "0123456789abcdef0123456789abcdef" }))
        .await;
    refused.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.json::<Value>()["type"], "operator-code-wrong");

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_signed_up_on_the_server_reaches_the_operators_list() {
    // given: an operator signed in on a server
    let signed_in = an_operator_signed_in_on_a_server("instance").await;
    let server = &signed_in.server;

    // then: her account reaches the list of accounts as operator
    let mut listed = Value::Null;
    for _ in 0..1_000 {
        listed = server.get("/api/accounts").await.json();
        if listed["accounts"][0]["operator"] == true {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(listed["accounts"][0]["email"], "ada@example.com");
    assert_eq!(
        listed["accounts"][0]["operator"], true,
        "the list only hears of an account through the outbox, its relay and the accounts' own listener"
    );

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_signed_in_on_the_server_invites_and_the_link_goes_where_the_instance_is_served()
 {
    // given: an operator signed in on a server
    let signed_in = an_operator_signed_in_on_a_server("inviting").await;

    // when: she invites an address
    signed_in
        .server
        .post("/api/invitations")
        .json(&json!({ "emails": ["grace@example.com"] }))
        .await
        .assert_status(StatusCode::CREATED);

    // then: one link to where the instance is served is mailed to the address
    mail_drop::invitation_token_mailed_to(&signed_in.drop, "grace@example.com")
        .await
        .expect("the link should have been mailed, once the issue was heard");
    let mailed: Vec<String> = fs::read_dir(&signed_in.drop)
        .expect("the drop should have been made")
        .map(|entry| fs::read_to_string(entry.expect("an entry").path()).expect("readable"))
        .filter(|mail| mail.contains("grace@example.com"))
        .collect();
    assert_eq!(mailed.len(), 1);
    assert!(
        mailed[0].contains("https://weaveling.example.com/invitation#"),
        "{}",
        mailed[0]
    );

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invitation_past_the_share_of_mail_for_notices_is_issued_unmailed_and_its_inviter_told()
{
    // given: an operator signed in on a server mailing one code and one notice an hour, her own code the one
    // and: a clock standing still in the middle of an hour, so the hour cannot turn while the test runs
    let signed_in = an_operator_signed_in_on_a_server_mailing_at_most(
        "sharing-the-budget",
        SignUp::Open,
        MailLimit {
            shared: SharedRateLimit::new(
                10,
                time::Duration::hours(1),
                vec![
                    Share {
                        name: CODES.to_owned(),
                        percent: 10,
                    },
                    Share {
                        name: NOTICES.to_owned(),
                        percent: 10,
                    },
                ],
            )
            .expect("the shares fit"),
        },
        Arc::new(FixedClock::new(
            OffsetDateTime::now_utc()
                .replace_minute(30)
                .expect("half past is a minute every hour has"),
        )),
    )
    .await;
    // and: an address invited and mailed, the codes used up holding back no notice
    signed_in
        .server
        .post("/api/invitations")
        .json(&json!({ "emails": ["grace@example.com"] }))
        .await
        .assert_status(StatusCode::CREATED);
    mail_drop::invitation_token_mailed_to(&signed_in.drop, "grace@example.com")
        .await
        .expect("the notice goes out though the codes are used up");

    // when: she invites another address
    signed_in
        .server
        .post("/api/invitations")
        .json(&json!({ "emails": ["bea@example.com"] }))
        .await
        .assert_status(StatusCode::CREATED);

    // then: her bell tells her the invitation could not be delivered, the cap used up
    let mut told = Value::Null;
    for _ in 0..1_000 {
        told = signed_in
            .server
            .get("/api/notifications?channel=bell")
            .await
            .json::<Value>()["notices"]
            .clone();
        if told[0]["about"]["kind"] == "not-delivered" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(told[0]["about"]["kind"], "not-delivered", "{told}");
    assert_eq!(told[0]["about"]["to"], "bea@example.com");
    assert_eq!(told[0]["about"]["about"]["kind"], "invited");
    // and: no mail went to the address
    let mailed = fs::read_dir(&signed_in.drop)
        .expect("the drop should have been made")
        .map(|entry| fs::read_to_string(entry.expect("an entry").path()).expect("readable"))
        .filter(|mail| mail.contains("bea@example.com"))
        .count();
    assert_eq!(mailed, 0);

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_follows_an_invitations_link_signs_up_and_in_at_once() {
    // given: an invitation mailed by an operator
    let signed_in = an_operator_signed_in_on_a_server("invited").await;
    signed_in
        .server
        .post("/api/invitations")
        .json(&json!({ "emails": ["grace@example.com"] }))
        .await
        .assert_status(StatusCode::CREATED);
    let token = mail_drop::invitation_token_mailed_to(&signed_in.drop, "grace@example.com")
        .await
        .expect("the link should have been mailed");

    // when: its link is followed to sign up
    let mut status = StatusCode::IM_A_TEAPOT;
    for _ in 0..1_000 {
        status = signed_in
            .server
            .post("/api/accounts/by-invitation")
            .do_not_save_cookies()
            .json(&json!({ "token": token, "name": "Grace", "password": "another long password" }))
            .await
            .status_code();
        if status != StatusCode::UNPROCESSABLE_ENTITY {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // then: the account is made
    assert_eq!(
        status,
        StatusCode::CREATED,
        "accounts hear of the invitation only through the outbox, its relay and their own listener"
    );
    // and: it may sign in
    signed_in
        .server
        .post("/api/sessions")
        .do_not_save_cookies()
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await
        .assert_status_ok();

    signed_in.end().await;
}

async fn listed_once(server: &TestServer, settled: impl Fn(&Value) -> bool) -> Value {
    let mut listed = Value::Null;
    for _ in 0..1_000 {
        listed = server.get("/api/invitations").await.json();
        if settled(&listed) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    listed
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invitation_is_listed_open_until_whoever_was_invited_signs_up() {
    // given: an operator signed in on a server
    let signed_in = an_operator_signed_in_on_a_server("listed").await;
    // when: she invites an address
    signed_in
        .server
        .post("/api/invitations")
        .json(&json!({ "emails": ["grace@example.com"] }))
        .await
        .assert_status(StatusCode::CREATED);

    // then: the invitation is listed open
    let open = listed_once(&signed_in.server, |listed| {
        listed["invitations"]
            .as_array()
            .is_some_and(|all| !all.is_empty())
    })
    .await;
    assert_eq!(open["invitations"][0]["email"], "grace@example.com");
    assert_eq!(open["invitations"][0]["status"], "open");

    // when: its link is followed to sign up, once the accounts heard of the invitation
    let token = mail_drop::invitation_token_mailed_to(&signed_in.drop, "grace@example.com")
        .await
        .expect("the link should have been mailed");
    let mut signed_up = StatusCode::UNPROCESSABLE_ENTITY;
    for _ in 0..1_000 {
        signed_up = signed_in
            .server
            .post("/api/accounts/by-invitation")
            .do_not_save_cookies()
            .json(&json!({ "token": token, "name": "Grace", "password": "another long password" }))
            .await
            .status_code();
        if signed_up != StatusCode::UNPROCESSABLE_ENTITY {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        signed_up,
        StatusCode::CREATED,
        "the invitation is listed by the invitations, the ticket kept by the accounts, each catching up on its own"
    );

    // then: it is listed no more
    let taken_up = listed_once(&signed_in.server, |listed| {
        listed["invitations"].as_array().is_some_and(Vec::is_empty)
    })
    .await;
    assert_eq!(
        taken_up["invitations"],
        json!([]),
        "accounts tell invitations it was taken up, and the list hears it from the invitation"
    );

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invitation_to_an_address_that_has_an_account_is_listed_as_declined_and_why() {
    // given: an operator signed in on a server
    let signed_in = an_operator_signed_in_on_a_server("declined").await;

    // when: she invites her own address
    signed_in
        .server
        .post("/api/invitations")
        .json(&json!({ "emails": ["ada@example.com"] }))
        .await
        .assert_status(StatusCode::CREATED);

    // then: the invitation is listed declined, and why
    let declined = listed_once(&signed_in.server, |listed| {
        listed["invitations"][0]["status"] == "declined"
    })
    .await;
    assert_eq!(declined["invitations"][0]["email"], "ada@example.com");
    assert_eq!(declined["invitations"][0]["status"], "declined");
    assert_eq!(
        declined["invitations"][0]["declined_for"], "address-has-account",
        "the operator's own address has an account, so accounts decline and invitations hear why"
    );

    signed_in.end().await;
}

#[tokio::test]
async fn invitations_are_made_only_where_there_are_accounts_and_only_behind_signing_in() {
    // given: a server with accounts and one without
    for (accounts, status) in [
        (Accounts::On, StatusCode::UNAUTHORIZED),
        (Accounts::Off, StatusCode::NOT_FOUND),
    ] {
        let server = TestServer::new(weaveling_instance::app(
            Adapters::in_memory(accounts, Arc::new(SystemClock)).await,
        ));

        // then: making an invitation asks for signing in, or is not found without accounts
        server
            .post("/api/invitations")
            .json(&json!({ "emails": ["grace@example.com"] }))
            .await
            .assert_status(status);
    }
}

#[tokio::test]
async fn an_invitation_is_turned_down_by_its_link_without_signing_in_where_there_are_accounts() {
    // given: a server with accounts and one without
    for (accounts, status) in [
        (Accounts::On, StatusCode::UNPROCESSABLE_ENTITY),
        (Accounts::Off, StatusCode::NOT_FOUND),
    ] {
        let server = TestServer::new(weaveling_instance::app(
            Adapters::in_memory(accounts, Arc::new(SystemClock)).await,
        ));

        // then: turning down by a link is weighed without signing in, or not found without accounts
        server
            .post("/api/invitations/decline")
            .json(&json!({ "token": "a link nobody was given" }))
            .await
            .assert_status(status);
    }
}

#[tokio::test]
async fn the_server_does_the_invitations_and_notifications_chores_only_where_there_are_accounts() {
    // given: a service with accounts and one without
    for (accounts, retiring) in [(Accounts::On, true), (Accounts::Off, false)] {
        let adapters = Adapters::in_memory(accounts, Arc::new(SystemClock)).await;

        // when: its chores are named
        let named: Vec<&str> = adapters
            .chores()
            .iter()
            .flat_map(|leased| leased.chores.iter().map(|chore| chore.named()))
            .collect();

        // then: only with accounts does it retire invitations and forget notices and hearings
        assert_eq!(named.contains(&"retire-due-invitations"), retiring);
        assert_eq!(named.contains(&"forget-old-notices"), retiring);
        assert_eq!(named.contains(&"forget-old-account-hearings"), retiring);
        assert_eq!(named.contains(&"sweep-deleted-accounts"), retiring);
        assert_eq!(named.contains(&"forget-old-account-tombstones"), retiring);
        assert_eq!(named.contains(&"forget-old-account-tries"), retiring);
        assert_eq!(named.contains(&"forget-old-invitation-tries"), retiring);
        // and: it forgets old refusals either way
        assert!(named.contains(&"forget-old-refusals"));
        // and: it forgets appearance tombstones either way
        assert!(
            named.contains(&"forget-old-appearance-tombstones"),
            "tombstones are laid with or without accounts"
        );
    }
}

#[tokio::test]
async fn without_accounts_the_one_local_person_may_do_everything_in_any_project() {
    // given: the authorizer of a service without accounts
    let authorizer = Adapters::in_memory(Accounts::Off, Arc::new(SystemClock))
        .await
        .authorizer();

    // then: the local person may do anything in any project
    for act in [Act::Read, Act::Write, Act::Manage] {
        assert!(
            authorizer
                .may(None, &Agent::Local, act, "project_1")
                .await
                .expect("nothing to ask")
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn on_a_server_whoever_starts_a_project_may_manage_it_and_nobody_else_may_read_it() {
    // given: an operator signed in on a server
    let signed_in = an_operator_signed_in_on_a_server("authorizing").await;
    let ada: Value = signed_in.server.get("/api/sessions/current").await.json();
    let ada = Agent::Account(
        ada["account"]
            .as_str()
            .expect("the session names its account")
            .into(),
    );
    // when: she starts a project
    let started: Value = signed_in
        .server
        .post("/api/projects")
        .json(&json!({ "name": "Guarded" }))
        .await
        .json();
    let project = started["id"].as_str().expect("a project has an id");

    // then: she may manage it
    let mut managing = false;
    for _ in 0..1_000 {
        managing = signed_in
            .authorizer
            .may(None, &ada, Act::Manage, project)
            .await
            .expect("asking should succeed");
        if managing {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    assert!(
        managing,
        "the start is relayed, its members founded and listed, and the authorizer asks the list"
    );
    // and: an account not in it may not read it
    assert!(
        !signed_in
            .authorizer
            .may(
                None,
                &Agent::Account("account_grace".into()),
                Act::Read,
                project
            )
            .await
            .expect("asking should succeed")
    );
    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn on_a_server_each_account_lists_only_the_projects_it_is_in() {
    // given: an operator signed in on a server
    let signed_in = an_operator_signed_in_on_a_server("listing").await;
    let server = &signed_in.server;
    // when: she starts a project
    let started: Value = server
        .post("/api/projects")
        .json(&json!({ "name": "Ada's own" }))
        .await
        .json();

    // then: she lists it alone
    let mut listed = Value::Null;
    for _ in 0..1_000 {
        listed = server.get("/api/projects").await.json();
        if listed[0]["id"] == started["id"] {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(listed[0]["id"], started["id"]);
    assert_eq!(listed.as_array().map(Vec::len), Some(1));

    // when: another account signs in
    server
        .post("/api/accounts")
        .json(&json!({ "email": "grace@example.com", "name": "Grace", "password": "another long password" }))
        .await
        .assert_status(StatusCode::ACCEPTED);
    server
        .post("/api/accounts/verification")
        .json(&json!({ "email": "grace@example.com", "code": mail_drop::code_dropped_for(&signed_in.drop, "grace@example.com") }))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    server
        .post("/api/sessions")
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await
        .assert_status_ok();

    // then: it lists none
    let theirs: Value = server.get("/api/projects").await.json();
    assert_eq!(
        theirs,
        json!([]),
        "Grace is in no project, so she sees none, Ada's least of all"
    );

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn on_a_server_one_socket_tells_an_account_of_an_invitation_to_its_address_and_of_its_project()
 {
    // given: an operator following the invitations to her address
    let signed_in = an_operator_signed_in_on_a_server("one-socket").await;
    let server = &signed_in.server;
    let ada: Value = server.get("/api/sessions/current").await.json();
    let mut socket = server
        .get_websocket("/api/live")
        .await
        .into_websocket()
        .await;
    let mut known = false;
    for _ in 0..50 {
        socket
            .send_json(&json!({ "do": "subscribe", "id": "bell", "topic": "invitations", "about": { "mine": "true" } }))
            .await;
        let told = tokio::time::timeout(Duration::from_millis(200), socket.receive_json::<Value>())
            .await
            .expect("told whether it is followed");
        known = told["told"] == "following";
        if known {
            break;
        }
    }
    assert!(
        known,
        "invitations hear her sign-up through the outbox, and know her address"
    );
    // and: following her projects
    socket
        .send_json(&json!({ "do": "subscribe", "id": "projects", "topic": "members", "about": { "mine": "true" } }))
        .await;
    let followed: Value = tokio::time::timeout(Duration::from_secs(1), socket.receive_json())
        .await
        .expect("told it is followed");
    assert_eq!(followed, json!({ "told": "following", "id": "projects" }));

    // when: she starts a project
    let started: Value = server
        .post("/api/projects")
        .json(&json!({ "name": "Shared on one socket" }))
        .await
        .json();
    // then: its founding is told on the socket
    let founded: Value = serde_json::from_str(
        &tokio::time::timeout(Duration::from_secs(5), socket.receive_text())
            .await
            .expect("the founding is told while it is fresh"),
    )
    .expect("told as JSON");
    assert_eq!(founded["id"], "projects");
    assert_eq!(founded["frame"]["of"], started["id"]);
    assert_eq!(founded["frame"]["event"]["name"], "FOUNDED");

    // when: she is invited into it
    let issued: Value = server
        .post("/api/invitations")
        .json(&json!({
            "emails": [ada["email"]],
            "scope": { "kind": "project", "project": started["id"], "role": "reader" },
        }))
        .await
        .json();
    // then: the invitation is told on the same socket
    let invited: Value = serde_json::from_str(
        &tokio::time::timeout(Duration::from_secs(5), socket.receive_text())
            .await
            .expect("the invitation is told while it is fresh"),
    )
    .expect("told as JSON");
    assert_eq!(invited["id"], "bell");
    assert_eq!(invited["frame"]["of"], issued[0]["id"]);

    signed_in.end().await;
}

#[tokio::test]
async fn the_one_socket_knows_every_topic_a_project_is_followed_by() {
    // given: a socket to a server
    let server = TestServer::builder()
        .http_transport()
        .build(weaveling_instance::app(
            Adapters::in_memory(Accounts::Off, Arc::new(SystemClock)).await,
        ));
    let mut socket = server
        .get_websocket("/api/live")
        .await
        .into_websocket()
        .await;

    // when: every topic a project is followed by is subscribed to, and one nobody registered
    for (topic, about) in [
        ("projects", json!({ "mine": "true" })),
        ("projects", json!({ "project": "project_1" })),
        ("boards", json!({ "board": "board_1" })),
        ("outlines", json!({ "outline": "outline_1" })),
        ("ideas", json!({ "project": "project_1" })),
        ("appearances", json!({ "idea": "idea_1" })),
        ("scenes", json!({ "project": "project_1" })),
        ("quotation-restylings", json!({ "project": "project_1" })),
        ("word-counts", json!({ "project": "project_1" })),
        ("nobody-registered-this", json!({})),
    ] {
        socket
            .send_json(&json!({ "do": "subscribe", "id": topic, "topic": topic, "about": about }))
            .await;
    }

    // then: only the one nobody registered is unknown
    let mut unknown = Vec::new();
    while let Ok(told) =
        tokio::time::timeout(Duration::from_millis(500), socket.receive_json::<Value>()).await
    {
        if told["why"] == "unknown-topic" {
            unknown.push(told["id"].clone());
        }
    }
    assert_eq!(
        unknown,
        vec![json!("nobody-registered-this")],
        "every other is known"
    );
}

#[tokio::test]
async fn the_one_socket_is_there_only_behind_signing_in_where_there_are_accounts() {
    // given: a server with accounts and one without
    for (accounts, status) in [
        (Accounts::On, StatusCode::UNAUTHORIZED),
        (Accounts::Off, StatusCode::SWITCHING_PROTOCOLS),
    ] {
        let server = TestServer::builder()
            .http_transport()
            .build(weaveling_instance::app(
                Adapters::in_memory(accounts, Arc::new(SystemClock)).await,
            ));

        // then: the socket asks for signing in where there are accounts and opens where there are none
        assert_eq!(
            server.get_websocket("/api/live").await.status_code(),
            status
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn on_a_server_a_project_is_not_there_for_an_account_not_in_it() {
    // given: a project its owner reads
    let signed_in = an_operator_signed_in_on_a_server("guarding").await;
    let server = &signed_in.server;
    let started: Value = server
        .post("/api/projects")
        .json(&json!({ "name": "Ada's own" }))
        .await
        .json();
    let at = format!("/api/projects/{}", started["id"].as_str().expect("an id"));

    let mut answered = StatusCode::NOT_FOUND;
    for _ in 0..1_000 {
        answered = server.get(&at).await.status_code();
        if answered == StatusCode::OK {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        answered,
        StatusCode::OK,
        "its owner reads it once the members have heard of her"
    );
    let book = format!(
        "/api/readings/live?project={}",
        started["id"].as_str().expect("an id")
    );
    let mut reading = StatusCode::NOT_FOUND;
    for _ in 0..1_000 {
        reading = server.get(&book).await.status_code();
        if reading == StatusCode::OK {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        reading,
        StatusCode::OK,
        "its owner reads its book once the readings have heard of her"
    );

    // when: another account signs in
    server
        .post("/api/accounts")
        .json(&json!({ "email": "grace@example.com", "name": "Grace", "password": "another long password" }))
        .await
        .assert_status(StatusCode::ACCEPTED);
    server
        .post("/api/accounts/verification")
        .json(&json!({ "email": "grace@example.com", "code": mail_drop::code_dropped_for(&signed_in.drop, "grace@example.com") }))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    server
        .post("/api/sessions")
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await
        .assert_status_ok();

    // then: it neither reads, renames nor deletes the project
    server.get(&at).await.assert_status(StatusCode::NOT_FOUND);
    server
        .patch(&at)
        .json(&json!({ "name": "Grace's now" }))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    server
        .delete(&at)
        .await
        .assert_status(StatusCode::NOT_FOUND);
    // and: neither lists nor captures its ideas
    let project = started["id"].as_str().expect("an id");
    server
        .get(&format!("/api/ideas?project={project}"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    server
        .post("/api/ideas")
        .json(&json!({ "project": project, "title": "Grace's idea" }))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    // and: does not read its book
    server.get(&book).await.assert_status(StatusCode::NOT_FOUND);
    // and: neither follows the project nor its ideas
    let mut socket = server
        .get_websocket("/api/live")
        .await
        .into_websocket()
        .await;
    for topic in ["projects", "ideas"] {
        socket
            .send_json(&json!({ "do": "subscribe", "id": topic, "topic": topic, "about": { "project": project } }))
            .await;
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), socket.receive_json::<Value>())
                .await
                .expect("told at once"),
            json!({ "told": "ended", "id": topic, "why": "not-there" })
        );
    }

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn on_a_server_signing_out_closes_the_one_socket_and_the_editing_socket_as_ended() {
    // given: an operator signed in on both sockets
    let signed_in = an_operator_signed_in_on_a_server("signing-out").await;
    let mut live = signed_in
        .server
        .get_websocket("/api/live")
        .await
        .into_websocket()
        .await;
    let mut editing = signed_in
        .server
        .get_websocket("/api/scenes/sync")
        .await
        .into_websocket()
        .await;

    // when: she signs out
    signed_in
        .server
        .delete("/api/sessions/current")
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: both close as ended
    for socket in [&mut live, &mut editing] {
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(1), socket.receive_message()).await,
            Ok(WsMessage::Close(Some(frame))) if u16::from(frame.code) == SESSION_ENDED
        ));
    }
    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn on_a_server_a_member_whose_role_was_changed_finds_it_in_their_notifications() {
    // given: an operator managing a project
    let signed_in = an_operator_signed_in_on_a_server("notified").await;
    let server = &signed_in.server;
    let ada: Value = server.get("/api/sessions/current").await.json();
    let ada = ada["account"]
        .as_str()
        .expect("the session names its account")
        .to_owned();
    let started: Value = server
        .post("/api/projects")
        .json(&json!({ "name": "Shared" }))
        .await
        .json();
    let project = started["id"].as_str().expect("an id").to_owned();
    let mut inviting = false;
    for _ in 0..1_000 {
        inviting = server
            .get(&format!("/api/invitations?project={project}"))
            .await
            .status_code()
            == StatusCode::OK;
        if inviting {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        inviting,
        "the invitations keep their own word of who manages a project, which trails its start"
    );
    // and: an account that joined it as author
    server
        .post("/api/invitations")
        .json(&json!({ "emails": ["grace@example.com"], "scope": { "kind": "project", "project": project, "role": "author" } }))
        .await
        .assert_status(StatusCode::CREATED);
    let token = mail_drop::invitation_token_mailed_to(&signed_in.drop, "grace@example.com")
        .await
        .expect("the link should have been mailed");
    server
        .post("/api/accounts/by-invitation")
        .do_not_save_cookies()
        .json(&json!({ "token": token, "name": "Grace", "password": "another long password" }))
        .await
        .assert_status(StatusCode::CREATED);
    let mut grace = None;
    for _ in 0..1_000 {
        let members: Value = server
            .get(&format!("/api/members?project={project}"))
            .await
            .json();
        grace = members
            .as_array()
            .and_then(|all| all.iter().find(|member| member["role"] == "author"))
            .and_then(|member| member["account"].as_str())
            .map(str::to_owned);
        if grace.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let grace = grace.expect("Grace joins the project she was invited into");

    // when: its role is changed to reader
    server
        .patch(&format!("/api/members/{project}/accounts/{grace}"))
        .json(&json!({ "role": "reader" }))
        .await
        .assert_status_ok();
    // and: it signs in
    server
        .post("/api/sessions")
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await
        .assert_status_ok();

    // then: it finds the change in its notifications
    let mut notices = Value::Null;
    for _ in 0..1_000 {
        notices = server
            .get("/api/notifications?channel=bell")
            .await
            .json::<Value>()["notices"]
            .clone();
        if notices[0]["names"]
            .as_object()
            .is_some_and(|names| names.len() == 2)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        notices[0]["about"],
        json!({ "kind": "role-changed", "project": project, "role": "reader", "by": ada }),
        "the change is relayed, noted for Grace, listed, and found on coming in"
    );
    // and: the notice names who changed it and the project
    assert_eq!(
        notices[0]["names"],
        json!({ ada: "Ada", project: "Shared" }),
        "who changed it and the project, by the names notifications heard"
    );

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn on_a_server_an_account_follows_its_notifications_on_the_one_socket() {
    // given: a socket of a signed in account
    let signed_in = an_operator_signed_in_on_a_server("notifications-live").await;
    let mut socket = signed_in
        .server
        .get_websocket("/api/live")
        .await
        .into_websocket()
        .await;

    // when: it follows its notifications
    socket
        .send_json(&json!({ "do": "subscribe", "id": "bell", "topic": "notifications", "about": { "mine": "true" } }))
        .await;

    // then: it is told it follows them
    let told: Value = tokio::time::timeout(Duration::from_secs(1), socket.receive_json())
        .await
        .expect("told whether it is followed");
    assert_eq!(told, json!({ "told": "following", "id": "bell" }));
    // and: nothing else is told yet
    assert!(
        tokio::time::timeout(Duration::from_millis(300), socket.receive_json::<Value>())
            .await
            .is_err(),
        "followed, neither unknown nor not there, and nothing to tell yet"
    );
    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn with_accounts_on_only_an_operator_reaches_the_refusals() {
    // given: an operator signed in on a server
    let signed_in = an_operator_signed_in_on_a_server("refusals").await;
    let server = &signed_in.server;

    // expect: the operator is answered the refusals, once the refusals heard she is one
    let mut listed = server.get("/api/refusals").await;
    for _ in 0..1_000 {
        if listed.status_code() == StatusCode::OK {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        listed = server.get("/api/refusals").await;
    }
    listed.assert_status_ok();
    assert_eq!(listed.json::<Value>()["matching"], 0);
    // and: nobody signed in is refused, for each of the refusals' routes
    for refused in [
        server
            .get("/api/refusals")
            .do_not_save_cookies()
            .clear_cookies()
            .await,
        server
            .post("/api/refusals/1/acknowledge")
            .do_not_save_cookies()
            .clear_cookies()
            .await,
        server
            .post("/api/refusals/1/retry")
            .do_not_save_cookies()
            .clear_cookies()
            .await,
        server
            .get("/api/refusals/summary")
            .do_not_save_cookies()
            .clear_cookies()
            .await,
        server
            .post("/api/refusals/retry")
            .json(&json!({ "listener": null, "acknowledged_too": false }))
            .do_not_save_cookies()
            .clear_cookies()
            .await,
    ] {
        refused.assert_status(StatusCode::UNAUTHORIZED);
    }

    // when: another account signs up and signs in
    server
        .post("/api/accounts")
        .do_not_save_cookies()
        .json(&json!({ "email": "grace@example.com", "name": "Grace", "password": "another long password" }))
        .await
        .assert_status(StatusCode::ACCEPTED);
    server
        .post("/api/accounts/verification")
        .do_not_save_cookies()
        .json(&json!({ "email": "grace@example.com", "code": mail_drop::code_dropped_for(&signed_in.drop, "grace@example.com") }))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    let grace = server
        .post("/api/sessions")
        .do_not_save_cookies()
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await;
    grace.assert_status_ok();
    let grace_cookie = grace
        .header("set-cookie")
        .to_str()
        .expect("a cookie is plain text")
        .split(';')
        .next()
        .expect("the cookie names the session")
        .to_owned();

    // then: she is refused the refusals, as no operator
    let refused = server
        .get("/api/refusals")
        .do_not_save_cookies()
        .clear_cookies()
        .add_header("cookie", grace_cookie.clone())
        .await;
    refused.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(refused.json::<Value>()["type"], "not-an-operator");
    // and: she is refused trying them all again too
    let trying_all = server
        .post("/api/refusals/retry")
        .json(&json!({ "listener": null, "acknowledged_too": false }))
        .do_not_save_cookies()
        .clear_cookies()
        .add_header("cookie", grace_cookie.clone())
        .await;
    trying_all.assert_status(StatusCode::FORBIDDEN);

    // when: each follows the refusals live
    let followed = |cookie: Option<String>| async move {
        let asked = server.get_websocket("/api/live");
        let asked = match cookie {
            Some(cookie) => asked
                .do_not_save_cookies()
                .clear_cookies()
                .add_header("cookie", cookie),
            None => asked,
        };
        let mut socket = asked.await.into_websocket().await;
        socket
            .send_json(
                &json!({ "do": "subscribe", "id": "refusals", "topic": "refusals", "about": {} }),
            )
            .await;

        tokio::time::timeout(Duration::from_secs(1), socket.receive_json::<Value>())
            .await
            .expect("told whether it is followed")
    };

    // then: the operator follows them
    assert_eq!(
        followed(None).await,
        json!({ "told": "following", "id": "refusals" })
    );
    // and: she is refused, as for something not there
    assert_eq!(
        followed(Some(grace_cookie.clone())).await,
        json!({ "told": "ended", "id": "refusals", "why": "not-there" })
    );

    signed_in.end().await;
}

/// Ada signed in as the operator on a server limited as given, at half past the hour.
async fn an_operator_signed_in_on_a_server_limiting(
    named: &str,
    limits: InstanceLimits,
) -> OperatorSignedIn {
    let drop = std::env::temp_dir().join(format!(
        "weaveling-{named}-mail-drop-{}",
        std::process::id()
    ));
    let _gone = fs::remove_dir_all(&drop);
    let adapters = Adapters::keeping_assets(
        Storage::InMemory(None),
        Carried::InTheDatabase,
        Accounts::On,
        Mailing::Dropped { into: drop.clone() }
            .mailer()
            .expect("a drop needs nothing more"),
        Some("https://weaveling.example.com".to_owned()),
        MailLimit::default(),
        limits,
        AssetSettings::default().keeping(Accounts::On),
        Secrets::drawn(),
        Arc::new(FixedClock::new(
            OffsetDateTime::now_utc()
                .replace_minute(30)
                .expect("half past is a minute every hour has"),
        )),
    )
    .await
    .expect("nothing kept in memory needs preparing");

    an_operator_signed_in_on(drop, adapters).await
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ip_address_asks_only_as_often_signed_in_nowhere_as_the_operator_set() {
    // given: a server letting one IP address ask twice every ten minutes while nobody is recognised
    let signed_in = an_operator_signed_in_on_a_server_limiting(
        "each-ip-address",
        InstanceLimits {
            each_ip_address: RateLimit {
                most: 2,
                per: time::Duration::minutes(10),
            },
            ..InstanceLimits::default()
        },
    )
    .await;
    let signing_in = |email: &'static str, from: &'static str| {
        signed_in
            .server
            .post("/api/sessions")
            .clear_cookies()
            .do_not_save_cookies()
            .add_header("x-forwarded-for", from)
            .json(&json!({ "email": email, "password": "not the one" }))
    };
    // and: two tries at signing in from one IP address, each as someone else
    for email in ["bea@example.com", "cleo@example.com"] {
        let tried = signing_in(email, "203.0.113.7").await;
        assert_ne!(tried.status_code(), StatusCode::TOO_MANY_REQUESTS);
    }

    // when: a third is tried from there
    let third = signing_in("dora@example.com", "203.0.113.7").await;

    // then: it is held back, told to wait for the next ten minutes
    third.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(third.json::<Value>()["type"], "too-many-tries");
    let wait: i64 = third
        .header("retry-after")
        .to_str()
        .expect("a wait is told in digits")
        .parse()
        .expect("a wait is told in seconds");
    assert!((1..=600).contains(&wait), "waits {wait} s");
    // and: another IP address still asks
    let elsewhere = signing_in("dora@example.com", "198.51.100.2").await;
    assert_ne!(elsewhere.status_code(), StatusCode::TOO_MANY_REQUESTS);
    // and: ada, signed in, is never counted by her IP address
    signed_in
        .server
        .post("/api/projects")
        .add_header("x-forwarded-for", "203.0.113.7")
        .json(&json!({ "name": "The Loom" }))
        .await
        .assert_status(StatusCode::CREATED);

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_holds_only_as_many_scenes_as_the_operator_set() {
    // given: a server letting a project hold one scene
    let signed_in = an_operator_signed_in_on_a_server_limiting(
        "scenes-each-project",
        InstanceLimits {
            scenes_each_project: 1,
            ..InstanceLimits::default()
        },
    )
    .await;
    // and: ada's project with its one scene, once the scenes have heard it was started
    let project: Value = signed_in
        .server
        .post("/api/projects")
        .json(&json!({ "name": "The Loom" }))
        .await
        .json();
    let creating = || {
        signed_in
            .server
            .post("/api/scenes")
            .json(&json!({ "project": project["id"] }))
    };
    let mut created = StatusCode::NOT_FOUND;
    for _ in 0..1_000 {
        created = creating().await.status_code();
        if created != StatusCode::NOT_FOUND {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(created, StatusCode::CREATED);

    // when: she creates another
    let another = creating().await;

    // then: it is refused, telling how many a project holds
    another.assert_status(StatusCode::CONFLICT);
    assert_eq!(another.json::<Value>()["most"], 1);

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_in_lets_in_only_as_many_tries_free_as_the_operator_set() {
    // given: a server letting signing in try once free for each address
    let signed_in = an_operator_signed_in_on_a_server_limiting(
        "tries-signing-in",
        InstanceLimits {
            tries: InstanceTries {
                signing_in: TriesLimit::free(1),
                ..InstanceTries::default()
            },
            ..InstanceLimits::default()
        },
    )
    .await;
    let signing_in = || {
        signed_in
            .server
            .post("/api/sessions")
            .do_not_save_cookies()
            .json(&json!({ "email": "ada@example.com", "password": "not the one" }))
    };
    // and: one wrong password given for ada
    let first = signing_in().await;
    assert_ne!(first.status_code(), StatusCode::TOO_MANY_REQUESTS);

    // when: another is given
    let second = signing_in().await;

    // then: it is held back
    second.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(second.json::<Value>()["type"], "too-many-tries");

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_invites_only_as_many_people_in_each_stretch_as_the_operator_set() {
    // given: a server letting one account invite one person every ten minutes
    let drop = std::env::temp_dir().join(format!(
        "weaveling-inviting-allowed-mail-drop-{}",
        std::process::id()
    ));
    let _gone = fs::remove_dir_all(&drop);
    let adapters = Adapters::keeping_assets(
        Storage::InMemory(None),
        Carried::InTheDatabase,
        Accounts::On,
        Mailing::Dropped { into: drop.clone() }
            .mailer()
            .expect("a drop needs nothing more"),
        Some("https://weaveling.example.com".to_owned()),
        MailLimit::default(),
        InstanceLimits {
            inviting: RateLimit {
                most: 1,
                per: time::Duration::minutes(10),
            },
            ..InstanceLimits::default()
        },
        AssetSettings::default().keeping(Accounts::On),
        Secrets::drawn(),
        Arc::new(FixedClock::new(
            OffsetDateTime::now_utc()
                .replace_minute(30)
                .expect("half past is a minute every hour has"),
        )),
    )
    .await
    .expect("nothing kept in memory needs preparing");
    let signed_in = an_operator_signed_in_on(drop, adapters).await;
    // and: ada having invited one person
    signed_in
        .server
        .post("/api/invitations")
        .json(&json!({ "emails": ["grace@example.com"] }))
        .await
        .assert_status(StatusCode::CREATED);

    // when: she invites another
    let another = signed_in
        .server
        .post("/api/invitations")
        .json(&json!({ "emails": ["bea@example.com"] }))
        .await;

    // then: she is told to wait for the next ten minutes, not the next hour
    another.assert_status(StatusCode::TOO_MANY_REQUESTS);
    let wait: i64 = another
        .header("retry-after")
        .to_str()
        .expect("a wait is told in digits")
        .parse()
        .expect("a wait is told in seconds");
    assert!((1..=600).contains(&wait), "waits {wait} s");

    signed_in.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_starts_only_as_many_projects_in_each_stretch_as_the_operator_set() {
    // given: a server letting one account start one project every ten minutes
    let drop = std::env::temp_dir().join(format!(
        "weaveling-each-hour-mail-drop-{}",
        std::process::id()
    ));
    let _gone = fs::remove_dir_all(&drop);
    let adapters = Adapters::keeping_assets(
        Storage::InMemory(None),
        Carried::InTheDatabase,
        Accounts::On,
        Mailing::Dropped { into: drop.clone() }
            .mailer()
            .expect("a drop needs nothing more"),
        Some("https://weaveling.example.com".to_owned()),
        MailLimit::default(),
        InstanceLimits {
            starting_projects: RateLimit {
                most: 1,
                per: time::Duration::minutes(10),
            },
            ..InstanceLimits::default()
        },
        AssetSettings::default().keeping(Accounts::On),
        Secrets::drawn(),
        Arc::new(FixedClock::new(
            OffsetDateTime::now_utc()
                .replace_minute(30)
                .expect("half past is a minute every hour has"),
        )),
    )
    .await
    .expect("nothing kept in memory needs preparing");
    let signed_in = an_operator_signed_in_on(drop, adapters).await;
    // and: ada having started one
    signed_in
        .server
        .post("/api/projects")
        .json(&json!({ "name": "The Loom" }))
        .await
        .assert_status(StatusCode::CREATED);

    // when: she starts another
    let another = signed_in
        .server
        .post("/api/projects")
        .json(&json!({ "name": "One too many" }))
        .await;

    // then: she is told to wait for the next ten minutes, not the next hour
    another.assert_status(StatusCode::TOO_MANY_REQUESTS);
    let wait: i64 = another
        .header("retry-after")
        .to_str()
        .expect("a wait is told in digits")
        .parse()
        .expect("a wait is told in seconds");
    assert!((1..=600).contains(&wait), "waits {wait} s");

    signed_in.end().await;
}
