use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::SecondStepWay;
use crate::accounts::sign_in::Forms;
use crate::shared::networking::act::Act;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

pub(super) fn said_hint(said: RwSignal<Option<&'static str>>) -> impl IntoView {
    move || {
        said.get().map(|message| {
            html::p()
                .class("hint")
                .role("status")
                .child(speech::said(message))
        })
    }
}

/// Offers to ask this way first from now on.
/// It is shown only when another way is currently asked first.
/// The choice is saved only after the step succeeds.
pub(super) fn first_from_now_on_box(
    forms: Forms,
    way: SecondStepWay,
    checked: RwSignal<bool>,
) -> impl IntoView {
    forms
        .owed()
        .is_some_and(|owed| owed.asked_way != way)
        .then(|| {
            html::label().class("first-from-now-on").child((
                html::input()
                    .r#type("checkbox")
                    .prop("checked", move || checked.get())
                    .on(ev::change, move |event| {
                        checked.set(event_target_checked(&event))
                    }),
                html::span().child(speech::said("second-step-first-from-now-on")),
            ))
        })
}

pub(super) fn asked(
    refused: Refused,
    answer: impl Future<Output = Result<(), ApiError>> + 'static,
) -> impl Future<Output = ()> + 'static {
    refused.clear();

    async move {
        if let Err(failed) = answer.await {
            refused.tell(failed);
        }
    }
}

pub(super) fn form(submit: impl Fn() + 'static, fields: impl IntoView + 'static) -> impl IntoView {
    html::form()
        .on(ev::submit, move |event| {
            event.prevent_default();
            submit();
        })
        .child(fields)
}

pub(super) fn submitting<T: Clone + PartialEq + Send + Sync + 'static>(
    label: impl Fn() -> String + Send + Sync + 'static,
    act: Act<T>,
    about: T,
) -> impl IntoView {
    html::button()
        .r#type("submit")
        .class("primary")
        .attr("aria-busy", move || act.busy_on(&about))
        .child(label)
}

pub(super) fn turning_asking<T: Clone + PartialEq + Send + Sync + 'static>(
    label: impl Fn() -> String + Send + Sync + 'static,
    act: Act<T>,
    about: T,
) -> impl IntoView {
    let pressed = about.clone();

    html::button()
        .r#type("button")
        .class("turning")
        .attr("aria-busy", move || act.busy_on(&pressed))
        .on(ev::click, move |_| act.start(about.clone()))
        .child(label)
}

pub(super) fn turning(
    label: impl Fn() -> String + Send + Sync + 'static,
    turn: impl Fn() + 'static,
) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("turning")
        .on(ev::click, move |_| turn())
        .child(label)
}

pub(super) fn field(
    label: impl Fn() -> String + Send + Sync + 'static,
    kind: &'static str,
    autocomplete: &'static str,
    value: RwSignal<String>,
) -> impl IntoView {
    html::label().class("field").child((
        html::span().child(label),
        html::input()
            .r#type(kind)
            .attr("autocomplete", autocomplete)
            .required(true)
            .prop("value", move || value.get())
            .on(ev::input, move |event| {
                value.set(event_target_value(&event))
            }),
    ))
}

pub(super) fn new_password_field(
    label: impl Fn() -> String + Send + Sync + 'static,
    value: RwSignal<String>,
) -> impl IntoView {
    field(label, "password", "new-password", value)
}

pub(super) fn password_hint() -> impl IntoView {
    html::small()
        .class("hint")
        .child(speech::said("sign-up-password-hint"))
}
