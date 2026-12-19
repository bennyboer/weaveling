use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::service;
use crate::accounts::sign_in::{Forms, form_pieces};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Answering the second step with one of the recovery codes.
#[derive(Clone, Copy)]
pub(super) struct RecoveryStepForm {
    forms: Forms,
    typed: RwSignal<String>,
    refused: Refused,
    answering: Act,
}

impl RecoveryStepForm {
    pub(super) fn among(forms: Forms) -> Self {
        let typed = RwSignal::new(String::new());
        let refused = Refused::new();
        let answering = Act::new(move |(), _: Here| {
            let given = typed.get_untracked();

            form_pieces::asked(refused, async move {
                let account = service::answer_with_recovery_code(&given)
                    .await
                    .map_err(|failed| forms.ran_out_or(failed))?;
                forms.session.answered_by_recovery_code(account);

                Ok(())
            })
        });

        Self {
            forms,
            typed,
            refused,
            answering,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("sign-in-heading")),
            self.forms.owing_as(),
            form_pieces::form(
                move || self.answering.start(()),
                (
                    self.code_field(),
                    html::small()
                        .class("hint")
                        .child(speech::said("second-step-recovery-hint")),
                    self.refused.shown(),
                    form_pieces::submitting(
                        speech::said("second-step-confirm"),
                        self.answering,
                        (),
                    ),
                ),
            ),
            self.forms.another_way(),
            html::p()
                .class("hint")
                .child(speech::said("second-step-no-codes")),
        )
    }

    fn code_field(self) -> impl IntoView {
        let typed = self.typed;

        html::label().class("field").child((
            html::span().child(speech::said("second-step-recovery-code")),
            html::input()
                .r#type("text")
                .class("recovery-code")
                .attr("autocomplete", "off")
                .attr("spellcheck", "false")
                .attr("autocapitalize", "off")
                .required(true)
                .prop("value", move || typed.get())
                .on(ev::input, move |event| {
                    typed.set(event_target_value(&event))
                }),
        ))
    }
}
