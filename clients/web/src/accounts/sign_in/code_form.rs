use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::accounts::service;
use crate::accounts::sign_in::{Form, Forms, code_boxes, form_pieces};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CodeAsk {
    Confirm,
    SendAgain,
}

/// Confirming the email with the code sent to it; a whole code is confirmed at once.
/// A new account on a link's page is then signed in with the password it chose.
#[derive(Clone, Copy)]
pub(super) struct CodeForm {
    forms: Forms,
    code: RwSignal<String>,
    refused: Refused,
    verifying: Act<CodeAsk>,
}

impl CodeForm {
    pub(super) fn among(forms: Forms) -> Self {
        let code = RwSignal::new(String::new());
        let refused = Refused::new();
        let verifying = Act::new(move |ask: CodeAsk, _: Here| {
            let (email, typed) = (forms.email.get_untracked(), code.get_untracked());
            form_pieces::asked(refused, async move {
                match ask {
                    CodeAsk::Confirm => {
                        crate::accounts::sign_in::code_form::verified(forms, code, &email, &typed)
                            .await
                    }
                    CodeAsk::SendAgain => service::send_code_again(&email).await.map(|()| {
                        code.set(String::new());
                        forms.notice.set(Some("code-sent-again"));
                    }),
                }
            })
        });
        Effect::new(move |_| {
            if code_boxes::is_whole(&code.get()) {
                verifying.start(CodeAsk::Confirm);
            }
        });

        Self {
            forms,
            code,
            refused,
            verifying,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("code-heading")),
            self.forms.sent_to(),
            self.forms.notice(),
            form_pieces::form(
                move || self.verifying.start(CodeAsk::Confirm),
                (
                    code_boxes::field(speech::said("code-field"), self.code),
                    self.refused.shown(),
                    form_pieces::submitting(
                        speech::said("code-confirm"),
                        self.verifying,
                        CodeAsk::Confirm,
                    ),
                ),
            ),
            form_pieces::turning_asking(
                speech::said("code-again"),
                self.verifying,
                CodeAsk::SendAgain,
            ),
            self.forms.turning("back-to-sign-in", Form::SignIn),
        )
    }
}

/// Verifies the email with the code typed; a wrong code is emptied.
async fn verified(
    forms: Forms,
    code: RwSignal<String>,
    email: &str,
    typed: &str,
) -> Result<(), ApiError> {
    let verified = service::verify(email, typed).await;
    if verified.is_err() {
        code.set(String::new());
    }
    verified?;
    forms.confirmed.set(true);
    if let Some(chosen) = forms.password_chosen.get_untracked() {
        let account = service::sign_in(email, &chosen).await?;
        if !account.owes_second_factor {
            forms.session.signed_in(account);
            return Ok(());
        }
    }
    forms.turn_to(Form::SignIn, Some("code-confirmed"));

    Ok(())
}
