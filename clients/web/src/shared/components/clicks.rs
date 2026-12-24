use leptos::ev;
use wasm_bindgen::JsCast;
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
