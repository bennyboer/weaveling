#![warn(clippy::too_many_lines)]

mod accounts;
mod act;
mod app;
mod appearances;
mod asking;
mod assets;
mod avatar;
mod blocking;
mod blocks;
mod boards;
mod button_group;
mod copy_button;
mod dialog;
mod drawer;
mod feedback;
mod guests;
mod http;
mod icons;
mod ideas;
mod ids;
mod instance;
mod invitations;
mod kept;
mod live;
mod members;
mod moment;
mod more_menu;
mod nearness;
mod notifications;
mod option_cards;
mod outline;
mod paged;
mod path;
mod people_field;
mod problem;
mod projects;
mod quiet_note;
mod readings;
mod refusals;
mod route;
mod scene_break;
mod scenes;
mod setup;
mod shell;
mod size;
mod speech;
mod statistics;
mod text_set_up;
mod theme;
mod tray;
mod wizard;
mod working_copy;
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
