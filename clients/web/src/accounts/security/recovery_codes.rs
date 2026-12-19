use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::security::Step;
use crate::shared::components::copy_button::copy_button;
use crate::speech;

pub(super) fn keeping(
    codes: Vec<String>,
    notice: &'static str,
    step: RwSignal<Step>,
) -> impl IntoView {
    let written = codes.join("\n");
    let to_copy = written.clone();

    (
        html::p()
            .class("notice")
            .role("status")
            .child(speech::said(notice)),
        html::h1().child(speech::said("two-step-codes-heading")),
        html::p()
            .class("hint")
            .child(speech::said("two-step-codes-hint")),
        html::ol().class("recovery-codes").child(
            codes
                .into_iter()
                .map(|code| html::li().child(code))
                .collect_view(),
        ),
        html::div().class("buttons").child((
            html::a()
                .class("button")
                .attr(
                    "href",
                    format!(
                        "data:text/plain;charset=utf-8,{}",
                        String::from(js_sys::encode_uri_component(&format!("{written}\n")))
                    ),
                )
                .attr("download", "weaveling-recovery-codes.txt")
                .child(speech::said("two-step-codes-download")),
            copy_button("two-step-codes-copy", to_copy),
            html::button()
                .r#type("button")
                .on(ev::click, |_| _ = window().print())
                .child(speech::said("two-step-codes-print")),
        )),
        codes_kept(step),
    )
}

/// The box that says the codes are kept, and the button that goes on only once it is ticked.
fn codes_kept(step: RwSignal<Step>) -> impl IntoView {
    let kept = RwSignal::new(false);

    html::div().class("done").child((
        html::label().class("kept").child((
            html::input()
                .r#type("checkbox")
                .prop("checked", move || kept.get())
                .on(ev::change, move |event| {
                    kept.set(event_target_checked(&event))
                }),
            html::span().child(speech::said("two-step-codes-kept")),
        )),
        html::button()
            .r#type("button")
            .class("primary")
            .prop("disabled", move || !kept.get())
            .on(ev::click, move |_| step.set(Step::Overview))
            .child(speech::said("two-step-done")),
    ))
}
