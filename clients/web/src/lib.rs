#![warn(clippy::too_many_lines)]

mod accounts;
mod app;
mod appearances;
mod assets;
mod blocking;
mod boards;
mod feedback;
mod guests;
mod ideas;
mod instance;
mod invitations;
mod members;
mod notifications;
mod outline;
mod projects;
mod readings;
mod refusals;
mod scenes;
mod shared;
mod shell;
mod speech;
mod statistics;
mod writing;

use leptos::prelude::*;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::app::App;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async {
        crate::speech::readied().await;
        mount_to_body(App);
    });
}
