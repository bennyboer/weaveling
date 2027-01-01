#![warn(clippy::too_many_lines)]

mod accounts;
mod app;
mod appearances;
mod assets;
mod blocking;
mod boards;
mod comments;
mod guests;
mod ideas;
mod instance;
mod invitations;
mod members;
mod notifications;
mod outline;
mod projects;
mod readings;
mod rebuilds;
mod refusals;
mod scenes;
mod shared;
mod shell;
mod speech;
mod statistics;
mod trash;
mod writing;

use leptos::prelude::*;

use crate::app::App;

#[cfg(feature = "in-page")]
pub use crate::shared::networking::in_page;

/// Starts the client: it reads its words, then shows the app on the page.
/// Built to run without a server, it waits to be started once the app in the page is handed over.
#[cfg_attr(not(feature = "in-page"), wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn start() {
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async {
        crate::speech::readied().await;
        mount_to_body(App);
    });
}
