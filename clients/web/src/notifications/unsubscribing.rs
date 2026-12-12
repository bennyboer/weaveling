use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::http::ApiError;
use crate::notifications::service;
use crate::problem;
use crate::shell;
use crate::speech;

/// What the page shows while mail is stopped or restarted.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Mailed {
    Asking,
    Stopped,
    Again,
    Nowhere,
    Failed(ApiError),
}

/// The page behind the link at the end of every mail.
/// It stops mail as soon as it opens, and offers a button to restart it.
pub fn unsubscribed_page(token: String) -> impl IntoView {
    let mailed = RwSignal::new(Mailed::Asking);
    let token = StoredValue::new(token);
    crate::notifications::unsubscribing::unsubscribe(mailed, token.get_value());
    let instance = window().location().host().unwrap_or_default();

    (
        shell::masthead(None),
        html::main()
            .class("signing-in unsubscribing")
            .child(move || match mailed.get() {
                Mailed::Asking => ().into_any(),
                Mailed::Failed(failure) => problem::problem(failure).into_any(),
                Mailed::Nowhere => (
                    html::h1().child(speech::said("unsubscribed-nowhere-title")),
                    html::p()
                        .class("hint")
                        .child(speech::said("unsubscribed-nowhere")),
                )
                    .into_any(),
                Mailed::Stopped => (
                    html::h1().child(speech::say_about(
                        "unsubscribed-title",
                        "instance",
                        &instance,
                    )),
                    html::p()
                        .class("hint")
                        .child(speech::said("unsubscribed-hint")),
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| {
                            crate::notifications::unsubscribing::resubscribe(
                                mailed,
                                token.get_value(),
                            );
                        })
                        .child(speech::said("unsubscribed-undo")),
                )
                    .into_any(),
                Mailed::Again => (
                    html::h1().child(speech::say_about(
                        "unsubscribed-again-title",
                        "instance",
                        &instance,
                    )),
                    html::p()
                        .class("hint")
                        .child(speech::said("unsubscribed-again-hint")),
                    html::button()
                        .r#type("button")
                        .class("quiet")
                        .on(ev::click, move |_| {
                            crate::notifications::unsubscribing::unsubscribe(
                                mailed,
                                token.get_value(),
                            );
                        })
                        .child(speech::said("unsubscribed-redo")),
                )
                    .into_any(),
            }),
    )
}

/// Stops mail, then shows the answer.
fn unsubscribe(mailed: RwSignal<Mailed>, token: String) {
    task::spawn_local(async move {
        let answer = service::unsubscribe(&token).await;
        _ = mailed.try_set(crate::notifications::unsubscribing::shown(
            answer,
            Mailed::Stopped,
        ));
    });
}

/// Restarts mail, then shows the answer.
fn resubscribe(mailed: RwSignal<Mailed>, token: String) {
    task::spawn_local(async move {
        let answer = service::resubscribe(&token).await;
        _ = mailed.try_set(crate::notifications::unsubscribing::shown(
            answer,
            Mailed::Again,
        ));
    });
}

/// What the page shows for an answer. A token nobody knows leads nowhere.
fn shown(answer: Result<(), ApiError>, done: Mailed) -> Mailed {
    match answer {
        Ok(()) => done,
        Err(ApiError::NotFound(_)) => Mailed::Nowhere,
        Err(failure) => Mailed::Failed(failure),
    }
}
