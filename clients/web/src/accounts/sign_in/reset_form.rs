use accounts_contract::refused;
use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::accounts::service;
use crate::accounts::sign_in::code_form::CodeAsk;
use crate::accounts::sign_in::{Form, Forms, code_boxes, form_pieces};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Resetting the password with the code sent to the email, or asking for another code.
#[derive(Clone, Copy)]
pub(super) struct ResetForm {
    forms: Forms,
    code: RwSignal<String>,
    password: RwSignal<String>,
    refused: Refused,
    resetting: Act<CodeAsk>,
}

impl ResetForm {
    pub(super) fn among(forms: Forms) -> Self {
        let code = RwSignal::new(String::new());
        let password = RwSignal::new(String::new());
        let refused = Refused::new();
        let resetting = Act::new(move |ask: CodeAsk, _: Here| {
            let (email, typed, chosen) = (
                forms.email.get_untracked(),
                code.get_untracked(),
                password.get_untracked(),
            );
            form_pieces::asked(refused, async move {
                match ask {
                    CodeAsk::Confirm => {
                        let reset = service::reset_password(&email, &typed, &chosen).await;
                        if matches!(&reset, Err(failed) if crate::shared::networking::http::refused_as(failed, refused::CODE_WRONG))
                        {
                            code.set(String::new());
                        }
                        reset.map(|()| forms.turn_to(Form::SignIn, Some("reset-done")))
                    }
                    CodeAsk::SendAgain => service::ask_to_reset_password(&email).await.map(|()| {
                        code.set(String::new());
                        forms.notice.set(Some("code-sent-again"));
                    }),
                }
            })
        });

        Self {
            forms,
            code,
            password,
            refused,
            resetting,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("reset-heading")),
            self.forms.sent_to(),
            self.forms.notice(),
            form_pieces::form(
                move || self.resetting.start(CodeAsk::Confirm),
                (
                    code_boxes::field(speech::said("code-field"), self.code),
                    form_pieces::new_password_field(speech::said("reset-password"), self.password),
                    form_pieces::password_hint(),
                    self.refused.shown(),
                    form_pieces::submitting(
                        speech::said("reset-confirm"),
                        self.resetting,
                        CodeAsk::Confirm,
                    ),
                ),
            ),
            form_pieces::turning_asking(
                speech::said("code-again"),
                self.resetting,
                CodeAsk::SendAgain,
            ),
            self.forms.turning("back-to-sign-in", Form::SignIn),
        )
    }
}
