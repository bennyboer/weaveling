use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// A dialog over the page, closed by its ×, by Escape, or by a click beside it.
pub fn modal(
    title: impl Into<Signal<String>>,
    style_class: &'static str,
    close: impl Fn() + Copy + Send + Sync + 'static,
    body: impl IntoView + 'static,
) -> impl IntoView {
    let escaping = window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            close();
        }
    });
    on_cleanup(move || escaping.remove());

    html::div()
        .class("overlay")
        .on(ev::click, move |_| close())
        .child(crate::shared::components::dialog::framed(
            title.into(),
            style_class,
            Some(
                html::button()
                    .r#type("button")
                    .class("dialog-close")
                    .attr("aria-label", speech::said("dialog-close"))
                    .attr("title", speech::said("dialog-close"))
                    .on(ev::click, move |_| close())
                    .child(icons::mark(Icon::Remove)),
            ),
            body,
        ))
}

/// A dialog over the page that only its own answers end, as each of them is a way on
/// and there is no way back: it has no ×, and neither Escape nor a click beside it closes it.
pub fn unclosable(
    title: impl Into<Signal<String>>,
    style_class: &'static str,
    body: impl IntoView + 'static,
) -> impl IntoView {
    html::div()
        .class("overlay")
        .child(crate::shared::components::dialog::framed(
            title.into(),
            style_class,
            None::<html::HtmlElement<html::Button, (), ()>>,
            body,
        ))
}

/// The answers at the foot of a dialog: Cancel, which closes it, and the dialog's own confirmation after it.
pub fn actions(
    cancel: impl Fn() + Copy + Send + Sync + 'static,
    confirm: impl IntoView + 'static,
) -> impl IntoView {
    html::div().class("dialog-actions").child((
        html::button()
            .r#type("button")
            .on(ev::click, move |_| cancel())
            .child(speech::said("cancel")),
        confirm,
    ))
}

fn framed(
    title: Signal<String>,
    style_class: &'static str,
    closing: Option<impl IntoView + 'static>,
    body: impl IntoView + 'static,
) -> impl IntoView {
    html::div()
        .class(format!("dialog {style_class}").trim_end().to_owned())
        .role("dialog")
        .attr("aria-modal", "true")
        .attr("aria-label", title)
        .on(ev::click, |event| event.stop_propagation())
        .child((closing, html::h2().child(title), body))
}
