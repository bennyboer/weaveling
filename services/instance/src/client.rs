use std::path::PathBuf;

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

/// Serves the client's files, and the client's page for every other address.
/// This way the client's own routes open when someone follows a link to them.
/// A file is handed out as its brotli or gzip copy where the build made one and the browser takes it.
/// The files keep their names from one build to the next, so a browser asks again each time it uses one,
/// and is told it did not change where it did not.
pub fn serving_the_client(routes: Router, client: ServedClient) -> Router {
    let page = routing::get(page).with_state(client.clone());
    let routes = match client.changes_told_at {
        Some(_) => routes.route(LIVE_RELOAD_AT, routing::get(live_reload)),
        None => routes,
    };
    let files = ServeDir::new(&client.dir)
        .precompressed_br()
        .precompressed_gzip()
        .fallback(page.clone());
    let served = Router::new()
        .route("/", page)
        .fallback_service(files)
        .layer(middleware::from_fn_with_state(
            client,
            crate::client::page_where_no_file_could_be,
        ))
        .layer(middleware::map_response(crate::client::asked_again));

    routes.merge(served)
}

/// The longest name a file may have, and the longest path, on the systems the server runs on.
const LONGEST_NAME: usize = 255;
const LONGEST_PATH: usize = 4096;

/// Answers with the page, as for any address without a file, where the address is longer than any file's could be.
/// Asked for such a file, the system refuses with an error of its own instead of saying there is none.
async fn page_where_no_file_could_be(
    State(client): State<ServedClient>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    let too_long =
        path.len() > LONGEST_PATH || path.split('/').any(|part| part.len() > LONGEST_NAME);

    match too_long {
        true => crate::client::page(State(client)).await,
        false => next.run(request).await,
    }
}

/// Lets the browser keep what it was handed, as long as it asks again before using it.
async fn asked_again(mut handed: Response) -> Response {
    handed
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));

    handed
}

async fn page(State(client): State<ServedClient>) -> Response {
    let Ok(written) = tokio::fs::read_to_string(client.dir.join(client.page)).await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "the client is not built yet: run cargo leptos build",
        )
            .into_response();
    };

    Html(match client.changes_told_at {
        Some(port) => listening_for_changes(&written, port),
        None => written,
    })
    .into_response()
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
