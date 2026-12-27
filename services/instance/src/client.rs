use std::path::PathBuf;

use assembly::ServedBuild;
use axum::Router;
use axum::extract::Request;
use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware;
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing;
use tower_http::services::ServeDir;

/// The client's page, which every address the server has no file for is answered with.
pub const CLIENT_PAGE: &str = "page.html";
/// The file in a built client that names its build. A release build writes it, a build while developing does not.
pub const CLIENT_BUILD: &str = "build";
/// The file in a built client that says when its build was made, in seconds since the epoch, written beside `build`.
pub const CLIENT_BUILT_AT: &str = "built-at";
/// Where the files of each build are found, under the name of the build.
const BUILDS_AT: &str = "/b/";
const LIVE_RELOAD_AT: &str = "/live-reload.js";
const LIVE_RELOAD: &str = include_str!("client/live_reload.js");

/// The built client this server serves next to `/api`, and the page in it that starts the client.
/// It also holds the port that `cargo leptos watch` reports changes on, while it is watching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedClient {
    pub dir: PathBuf,
    pub page: &'static str,
    pub changes_told_at: Option<u16>,
}

/// A built client as it is handed out: its folder and page, and its build where it names one.
#[derive(Debug, Clone)]
struct Handed {
    client: ServedClient,
    build: Option<ServedBuild>,
}

/// Serves the client's files, and the client's page for every other address.
/// This way the client's own routes open when someone follows a link to them.
/// A file is handed out as its brotli or gzip copy where the build made one and the browser takes it.
/// A browser asks again each time it uses a file, and is told it did not change where it did not.
///
/// A client with a named build is also handed out under `/b/<build>/`, and its page loads it from there.
/// So a tab keeps loading the files of the build it started with, even once another build is served.
/// Any other address under `/b/` is not found, as it names a build this server does not hold.
/// The page also names its build, so the client can tell when the server hands out a newer one.
pub fn serving_the_client(routes: Router, client: ServedClient) -> Router {
    let handed = Handed {
        build: crate::client::served_build(&client),
        client,
    };
    let page = routing::get(page).with_state(handed.clone());
    let routes = match handed.client.changes_told_at {
        Some(_) => routes.route(LIVE_RELOAD_AT, routing::get(live_reload)),
        None => routes,
    };
    let files = || {
        ServeDir::new(&handed.client.dir)
            .precompressed_br()
            .precompressed_gzip()
    };
    let served = Router::new()
        .route("/", page.clone())
        .fallback_service(files().fallback(page));
    let served = match &handed.build {
        Some(build) => served.nest_service(&format!("{BUILDS_AT}{}", build.name), files()),
        None => served,
    };
    let served = served
        .layer(middleware::from_fn_with_state(
            handed,
            crate::client::page_where_no_file_could_be,
        ))
        .layer(middleware::map_response(crate::client::asked_again));

    routes.merge(served)
}

/// The client's build, where its folder names one that is safe to write into an address, and says when it was made.
pub fn served_build(client: &ServedClient) -> Option<ServedBuild> {
    let named = std::fs::read_to_string(client.dir.join(CLIENT_BUILD)).ok()?;
    let name = named.trim();
    let plain =
        !name.is_empty() && name.len() <= 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
    let built_at = std::fs::read_to_string(client.dir.join(CLIENT_BUILT_AT))
        .ok()?
        .trim()
        .parse()
        .ok()?;

    plain.then(|| ServedBuild {
        name: name.to_owned(),
        built_at,
    })
}

/// The longest name a file may have, and the longest path, on the systems the server runs on.
const LONGEST_NAME: usize = 255;
const LONGEST_PATH: usize = 4096;

/// Answers with the page, as for any address without a file, where the address is longer than any file's could be.
/// Asked for such a file, the system refuses with an error of its own instead of saying there is none.
/// Under `/b/`, such an address is not found instead, and so is one naming a build this server does not hold.
async fn page_where_no_file_could_be(
    State(handed): State<Handed>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    let too_long =
        path.len() > LONGEST_PATH || path.split('/').any(|part| part.len() > LONGEST_NAME);
    let held = handed
        .build
        .as_ref()
        .is_some_and(|build| path.starts_with(&format!("{BUILDS_AT}{}/", build.name)));

    match (path.starts_with(BUILDS_AT), too_long) {
        (true, true) => StatusCode::NOT_FOUND.into_response(),
        (true, false) if !held => StatusCode::NOT_FOUND.into_response(),
        (false, true) => crate::client::page(State(handed)).await,
        _ => next.run(request).await,
    }
}

/// Lets the browser keep what it was handed, as long as it asks again before using it.
async fn asked_again(mut handed: Response) -> Response {
    handed
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));

    handed
}

async fn page(State(Handed { client, build }): State<Handed>) -> Response {
    let Ok(written) = tokio::fs::read_to_string(client.dir.join(client.page)).await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "the client is not built yet: run cargo leptos build",
        )
            .into_response();
    };

    let written = match build {
        Some(build) => crate::client::loading_from(&written, &build),
        None => written,
    };

    Html(match client.changes_told_at {
        Some(port) => listening_for_changes(&written, port),
        None => written,
    })
    .into_response()
}

/// The page, loading the client's files from the folder of its build, and naming the build in a meta element.
fn loading_from(written: &str, build: &ServedBuild) -> String {
    let folder = format!("\"{BUILDS_AT}{}/", build.name);
    let named = format!(
        "<meta name=\"weaveling-build\" content=\"{}\" data-built-at=\"{}\" />\n  </head>",
        build.name, build.built_at
    );

    written
        .replace("\"/pkg/", &format!("{folder}pkg/"))
        .replace("\"/start.js\"", &format!("{folder}start.js\""))
        .replacen("</head>", &named, 1)
}

async fn live_reload() -> Response {
    ([(CONTENT_TYPE, "text/javascript")], LIVE_RELOAD).into_response()
}

fn listening_for_changes(written: &str, port: u16) -> String {
    let script =
        format!("<script src=\"{LIVE_RELOAD_AT}\" data-port=\"{port}\"></script>\n  </head>");

    written.replacen("</head>", &script, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_listens_for_changes_on_the_port_told_and_only_once() {
        // given: the client's page
        let written = "<html><head><title>W</title></head><body></body></html>";

        // when: it is handed out while cargo leptos watches
        let handed = listening_for_changes(written, 3001);

        // then: the live reload is started with that port, before the head ends
        assert!(handed.contains("<script src=\"/live-reload.js\" data-port=\"3001\"></script>"));
        assert_eq!(handed.matches("<script").count(), 1);
        assert!(handed.find("3001").unwrap() < handed.find("</head>").unwrap());
    }
}
