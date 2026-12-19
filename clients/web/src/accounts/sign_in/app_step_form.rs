use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::accounts::sign_in::{Forms, code_boxes, form_pieces};
use crate::accounts::{PreferredWay, SecondStepWay, service};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Answering the second step with a code from the authenticator app; a whole code is answered at once.
#[derive(Clone, Copy)]
pub(super) struct AppStepForm {
    forms: Forms,
    code: RwSignal<String>,
    refused: Refused,
    first_from_now_on: RwSignal<bool>,
    answering: Act,
}

impl AppStepForm {
    pub(super) fn among(forms: Forms) -> Self {
        let code = RwSignal::new(String::new());
        let refused = Refused::new();
        let first_from_now_on = RwSignal::new(false);
        let answering = Act::new(move |(), _: Here| {
            let typed = code.get_untracked();
            let making_first = first_from_now_on.get_untracked();

            form_pieces::asked(refused, async move {
                match service::answer_with_totp(&typed).await {
                    Ok(account) => {
                        if making_first {
                            _ = service::choose_preferred_way(PreferredWay::Chosen(
                                SecondStepWay::Totp,
                            ))
                            .await;
                        }
                        forms.session.signed_in(account);
                        Ok(())
                    }
                    Err(failed) => {
                        code.set(String::new());
                        Err(forms.ran_out_or(failed))
                    }
                }
            })
        });
        Effect::new(move |_| {
            if code_boxes::is_whole(&code.get()) {
                answering.start(());
            }
        });

        Self {
            forms,
            code,
            refused,
            first_from_now_on,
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
                    code_boxes::field(speech::said("second-step-code"), self.code),
                    form_pieces::first_from_now_on_box(
                        self.forms,
                        SecondStepWay::Totp,
                        self.first_from_now_on,
                    ),
                    self.refused.shown(),
                    form_pieces::submitting(
                        speech::said("second-step-confirm"),
                        self.answering,
                        (),
                    ),
                ),
            ),
            self.forms.another_way(),
        )
    }
}
