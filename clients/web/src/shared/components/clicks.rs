use leptos::prelude::*;
use leptos::{ev, html};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::Element;

/// Keeps a click inside a menu or dialog from reaching the page around it, where a click closes the menu.
/// A click on a link still goes on, because the router follows links from the window.
/// Kept inside, a link would be left to the browser, which loads the whole page again.
pub fn kept_inside(event: ev::MouseEvent) {
    let on_a_link = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| element.closest("a[href]").ok().flatten())
        .is_some();
    if !on_a_link {
        event.stop_propagation();
    }
}

/// Closes a menu on any click outside it, while the click still reaches everything else.
/// So opening one menu closes another that is open.
/// The click's path is the one it took when it happened, so a click on a part of the menu
/// that the click itself takes away still counts as inside.
pub fn closed_by_a_click_outside(inside: NodeRef<html::Div>, close: impl Fn() + 'static) {
    let clicking = window_event_listener(ev::click, move |event| {
        let Some(menu) = inside.get_untracked() else {
            return;
        };
        if !event.composed_path().includes(&JsValue::from(menu), 0) {
            close();
        }
    });
    on_cleanup(move || clicking.remove());
}
