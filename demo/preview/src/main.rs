use std::env;
use std::path::PathBuf;

use axum::Router;
use instance::ServedClient;
use tokio::net::TcpListener;

const SITE_ROOT: &str = "target/site-demo";
const SITE_ADDR: &str = "127.0.0.1:3300";
const DEMO_PAGE: &str = "demo.html";

/// Serves the demo's built files, as GitHub Pages will, so it can be tried here first.
/// There is no server behind it: the app runs in the page.
/// Started by `cargo leptos watch --split --project demo`, it also tells the page when it was built again.
#[tokio::main]
async fn main() {
    let dir = env::var("LEPTOS_SITE_ROOT").map_or_else(|_| PathBuf::from(SITE_ROOT), PathBuf::from);
    let address = env::var("LEPTOS_SITE_ADDR").unwrap_or_else(|_| SITE_ADDR.to_owned());
    let changes_told_at = (env::var("LEPTOS_WATCH").as_deref() == Ok("true"))
        .then(|| env::var("LEPTOS_RELOAD_PORT").ok()?.trim().parse().ok())
        .flatten();
    let routes = instance::serving_the_client(
        Router::new(),
        ServedClient {
            dir,
            page: DEMO_PAGE,
            changes_told_at,
        },
    );
    let listener = TcpListener::bind(&address)
        .await
        .unwrap_or_else(|why| panic!("cannot listen at {address}: {why}"));
    println!("the demo is at http://{address}");

    axum::serve(listener, routes)
        .await
        .expect("should serve the demo");
}
