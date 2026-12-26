use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;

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
        .on(ev::click, move |event| {
            if event.target() == event.current_target() {
                close();
            }
        })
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
    let held = NodeRef::<html::Div>::new();
    let opener = StoredValue::new_local(document().active_element());
    held.on_load(move |dialog| {
        _ = request_animation_frame(move || {
            crate::shared::components::dialog::focused_within(&dialog)
        });
    });
    on_cleanup(move || {
        _ = opener.try_with_value(crate::shared::components::dialog::focus_given_back);
    });

    html::div()
        .node_ref(held)
        .class(format!("dialog {style_class}").trim_end().to_owned())
        .role("dialog")
        .attr("aria-modal", "true")
        .attr("aria-label", title)
        .attr("tabindex", "-1")
        .on(ev::keydown, move |event| {
            if let Some(dialog) = held.get_untracked() {
                crate::shared::components::dialog::kept_within(&event, &dialog);
            }
        })
        .child((closing, html::h2().child(title), body))
}

/// What may hold the focus inside a dialog, in the order Tab moves through it.
const FOCUSABLE: &str = "a[href], button:not([disabled]), input:not([disabled]):not([type=hidden]), \
                         select:not([disabled]), textarea:not([disabled]), [contenteditable=true], \
                         [tabindex]:not([tabindex='-1'])";

/// Where the focus goes as a dialog opens: its first field to fill in, else the first of its answers at its foot.
const FIRST_FOCUSED: [&str; 2] = [
    "input:not([disabled]):not([type=hidden]), select:not([disabled]), textarea:not([disabled]), \
     [contenteditable=true]",
    ".dialog-actions button:not([disabled])",
];

/// Moves the focus into a dialog that just opened, unless the dialog placed it there itself:
/// on its first field, else on its first answer, else on the dialog, so the keyboard starts inside it.
fn focused_within(dialog: &web_sys::HtmlElement) {
    let holding = document()
        .active_element()
        .is_some_and(|active| dialog.contains(Some(&active)));
    if holding {
        return;
    }
    let first = FIRST_FOCUSED.iter().find_map(|selector| {
        crate::shared::components::dialog::seen_within(dialog, selector)
            .into_iter()
            .next()
    });
    match first {
        Some(first) => _ = first.focus(),
        None => _ = dialog.focus(),
    }
}

/// Keeps Tab and Shift+Tab inside a dialog, going round from its last element to its first and back.
fn kept_within(event: &ev::KeyboardEvent, dialog: &web_sys::HtmlElement) {
    if event.key() != "Tab" {
        return;
    }
    let focusable = crate::shared::components::dialog::seen_within(dialog, FOCUSABLE);
    let (Some(first), Some(last)) = (focusable.first(), focusable.last()) else {
        return;
    };
    let active = document().active_element();
    let on = |element: &web_sys::HtmlElement| {
        active
            .as_ref()
            .is_some_and(|active| active == element.unchecked_ref::<web_sys::Element>())
    };
    let on_the_dialog = active
        .as_ref()
        .is_some_and(|active| active == dialog.unchecked_ref::<web_sys::Element>());
    if event.shift_key() && (on(first) || on_the_dialog) {
        event.prevent_default();
        _ = last.focus();
    } else if !event.shift_key() && on(last) {
        event.prevent_default();
        _ = first.focus();
    }
}

/// Gives the focus back to what opened the dialog, if it is still on the page.
fn focus_given_back(opener: &Option<web_sys::Element>) {
    if let Some(opener) = opener
        .as_ref()
        .and_then(|opener| opener.dyn_ref::<web_sys::HtmlElement>())
        && opener.is_connected()
    {
        _ = opener.focus();
    }
}

/// The elements inside a dialog that match, as far as they are shown, in the order of the page.
fn seen_within(dialog: &web_sys::HtmlElement, selector: &str) -> Vec<web_sys::HtmlElement> {
    let Ok(found) = dialog.query_selector_all(selector) else {
        return Vec::new();
    };

    (0..found.length())
        .filter_map(|nth| found.get(nth))
        .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|element| element.get_client_rects().length() > 0)
        .collect()
}
