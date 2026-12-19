use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::authenticator::{self, NoKey};
use crate::accounts::sign_in::{Forms, form_pieces};
use crate::accounts::{PreferredWay, SecondStepWay, service};
use crate::shared::components::icons::{self, Icon};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Asks the user to touch one of the account's keys.
/// The browser's own dialog opens only when the user asks for it.
/// This way, someone who wants to use another way is not interrupted.
#[derive(Clone, Copy)]
pub(super) struct KeyStepForm {
    forms: Forms,
    refused: Refused,
    said: RwSignal<Option<&'static str>>,
    first_from_now_on: RwSignal<bool>,
    answering: Act,
}

impl KeyStepForm {
    pub(super) fn among(forms: Forms) -> Self {
        let refused = Refused::new();
        let said = RwSignal::new(None::<&'static str>);
        let first_from_now_on = RwSignal::new(false);
        let answering = Act::new(move |(), _: Here| {
            said.set(None);
            let making_first = first_from_now_on.get_untracked();

            form_pieces::asked(
                refused,
                crate::accounts::sign_in::key_step_form::key_touched(forms, said, making_first),
            )
        });

        Self {
            forms,
            refused,
            said,
            first_from_now_on,
            answering,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("sign-in-heading")),
            self.forms.owing_as(),
            html::section().class("key-asked").child((
                icons::mark(Icon::Key),
                html::p().child(speech::said("second-step-key-touch")),
                form_pieces::said_hint(self.said),
                self.refused.shown(),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .attr("aria-busy", move || self.answering.busy())
                    .on(ev::click, move |_| self.answering.start(()))
                    .child(speech::said("second-step-key-use")),
                form_pieces::first_from_now_on_box(
                    self.forms,
                    SecondStepWay::Key,
                    self.first_from_now_on,
                ),
            )),
            self.forms.another_way(),
        )
    }
}

/// Answers the second step with a key touched; one not touched is said.
async fn key_touched(
    forms: Forms,
    said: RwSignal<Option<&'static str>>,
    making_first: bool,
) -> Result<(), ApiError> {
    let asked = service::begin_answering_with_key()
        .await
        .map_err(|failed| forms.ran_out_or(failed))?;
    let touch = match authenticator::touched(&asked).await {
        Ok(touch) => touch,
        Err(NoKey::Cancelled | NoKey::HeldAlready) => {
            said.set(Some("second-step-key-not-touched"));
            return Ok(());
        }
        Err(NoKey::Failed) => {
            said.set(Some("second-step-key-failed"));
            return Ok(());
        }
    };
    let account = service::answer_with_key(touch)
        .await
        .map_err(|failed| forms.ran_out_or(failed))?;
    if making_first {
        _ = service::choose_preferred_way(PreferredWay::Chosen(SecondStepWay::Key)).await;
    }
    forms.session.signed_in(account);

    Ok(())
}
