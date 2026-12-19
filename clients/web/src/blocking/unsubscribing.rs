use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::blocking::service;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem;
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
    (shell::masthead(None), Unsubscribing::by_link(token).view())
}

/// Mail from the instance stopped or restarted by the token of the link in a mail.
#[derive(Clone, Copy)]
struct Unsubscribing {
    token: StoredValue<String>,
    mailed: RwSignal<Mailed>,
    instance: StoredValue<String>,
}

impl Unsubscribing {
    /// Stops mail by the link's token at once.
    fn by_link(token: String) -> Self {
        let unsubscribing = Self {
            token: StoredValue::new(token),
            mailed: RwSignal::new(Mailed::Asking),
            instance: StoredValue::new(window().location().host().unwrap_or_default()),
        };
        unsubscribing.unsubscribe();

        unsubscribing
    }

    /// Stops mail, then shows the answer.
    fn unsubscribe(self) {
        task::spawn_local(async move {
            let answer = service::unsubscribe(&self.token.get_value()).await;
            _ = self.mailed.try_set(crate::blocking::unsubscribing::shown(
                answer,
                Mailed::Stopped,
            ));
        });
    }

    /// Restarts mail, then shows the answer.
    fn resubscribe(self) {
        task::spawn_local(async move {
            let answer = service::resubscribe(&self.token.get_value()).await;
            _ = self
                .mailed
                .try_set(crate::blocking::unsubscribing::shown(answer, Mailed::Again));
        });
    }

    fn view(self) -> impl IntoView {
        html::main()
            .class("signing-in unsubscribing")
            .child(move || match self.mailed.get() {
                Mailed::Asking => ().into_any(),
                Mailed::Failed(failure) => problem::problem(failure).into_any(),
                Mailed::Nowhere => (
                    html::h1().child(speech::said("unsubscribed-nowhere-title")),
                    html::p()
                        .class("hint")
                        .child(speech::said("unsubscribed-nowhere")),
                )
                    .into_any(),
                Mailed::Stopped => self.stopped().into_any(),
                Mailed::Again => self.again().into_any(),
            })
    }

    fn stopped(self) -> impl IntoView {
        (
            html::h1().child(speech::say_with(
                "unsubscribed-title",
                &[("instance", self.instance.get_value().into())],
            )),
            html::p()
                .class("hint")
                .child(speech::said("unsubscribed-hint")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.resubscribe())
                .child(speech::said("unsubscribed-undo")),
        )
    }

    fn again(self) -> impl IntoView {
        (
            html::h1().child(speech::say_with(
                "unsubscribed-again-title",
                &[("instance", self.instance.get_value().into())],
            )),
            html::p()
                .class("hint")
                .child(speech::said("unsubscribed-again-hint")),
            html::button()
                .r#type("button")
                .class("quiet")
                .on(ev::click, move |_| self.unsubscribe())
                .child(speech::said("unsubscribed-redo")),
        )
    }
}

/// What the page shows for an answer. A token nobody knows leads nowhere.
fn shown(answer: Result<(), ApiError>, done: Mailed) -> Mailed {
    match answer {
        Ok(()) => done,
        Err(ApiError::NotFound(_)) => Mailed::Nowhere,
        Err(failure) => Mailed::Failed(failure),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_nobody_knows_leads_nowhere_and_any_other_failure_is_told() {
        // expect: an answer that went through shows what was done
        assert_eq!(shown(Ok(()), Mailed::Again), Mailed::Again);
        // and: a token nobody knows leads nowhere
        assert_eq!(
            shown(Err(ApiError::NotFound("link")), Mailed::Stopped),
            Mailed::Nowhere
        );
        // and: any other failure is told as it is
        assert_eq!(
            shown(Err(ApiError::Offline), Mailed::Stopped),
            Mailed::Failed(ApiError::Offline)
        );
    }
}
