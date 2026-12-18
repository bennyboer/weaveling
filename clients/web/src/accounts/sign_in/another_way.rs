use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::SecondStepWay;
use crate::accounts::sign_in::{Form, Forms};
use crate::speech;

/// Lists every way that can answer the account's second step.
/// The way that is asked first is marked, and recovery codes come last.
pub(super) fn another_way_form(forms: Forms) -> impl IntoView {
    let owed = forms.owed();
    let way = move |form: Form, title: &'static str, hint: &'static str, first: bool| {
        html::li().child(
            html::button()
                .r#type("button")
                .class("way")
                .on(ev::click, move |_| forms.turn_to(form, None))
                .child((
                    html::span().class("title").child(speech::said(title)),
                    html::span().class("hint").child(speech::said(if first {
                        "another-way-asked-first"
                    } else {
                        hint
                    })),
                )),
        )
    };
    let asked_way = owed.map(|owed| owed.asked_way);

    (
        html::h1().child(speech::said("another-way-heading")),
        forms.owing_as(),
        html::p()
            .class("hint")
            .child(speech::said("another-way-hint")),
        html::ul().class("other-ways").child((
            owed.is_some_and(|owed| owed.answered_by_key).then(|| {
                way(
                    Form::KeyStep,
                    "another-way-key",
                    "another-way-key-hint",
                    asked_way == Some(SecondStepWay::Key),
                )
            }),
            owed.is_none_or(|owed| owed.answered_by_totp).then(|| {
                way(
                    Form::SecondStep,
                    "another-way-app",
                    "another-way-app-hint",
                    asked_way == Some(SecondStepWay::Totp),
                )
            }),
            way(
                Form::RecoveryStep,
                "another-way-recovery",
                "another-way-recovery-hint",
                false,
            ),
        )),
    )
}
