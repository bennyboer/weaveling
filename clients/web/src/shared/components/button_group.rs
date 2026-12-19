use leptos::prelude::*;
use leptos::{IntoView, ev, html};

/// Buttons side by side to choose one of, named as a group for whoever cannot see them together.
pub fn button_group(
    named: impl Fn() -> String + Send + Sync + 'static,
    buttons: impl IntoView + 'static,
) -> impl IntoView {
    html::div()
        .class("button-group")
        .role("group")
        .attr("aria-label", named)
        .child(buttons)
}

/// One of a group's buttons, pressed while it stands chosen. A button showing only a mark is named in words.
pub fn group_button(
    pressed: Signal<bool>,
    press: impl Fn() + 'static,
    shown: impl IntoView + 'static,
    named: Option<Signal<String>>,
) -> impl IntoView {
    html::button()
        .r#type("button")
        .attr("aria-pressed", move || pressed.get().to_string())
        .attr("aria-label", move || named.map(|named| named.get()))
        .on(ev::click, move |_| press())
        .child(shown)
}
