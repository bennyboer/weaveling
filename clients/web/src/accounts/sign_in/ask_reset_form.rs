use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::accounts::service;
use crate::accounts::sign_in::{Form, Forms, form_pieces};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Asking to reset the password: a code is sent to the email.
#[derive(Clone, Copy)]
pub(super) struct AskResetForm {
    forms: Forms,
    refused: Refused,
    asking: Act,
}

impl AskResetForm {
    pub(super) fn among(forms: Forms) -> Self {
        let refused = Refused::new();
        let asking = Act::new(move |(), _: Here| {
            let email = forms.email.get_untracked();
            form_pieces::asked(refused, async move {
                service::ask_to_reset_password(&email)
                    .await
                    .map(|()| forms.turn_to(Form::Reset, None))
            })
        });

        Self {
            forms,
            refused,
            asking,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("reset-heading")),
            form_pieces::form(
                move || self.asking.start(()),
                (
                    form_pieces::field(
                        speech::said("sign-in-email"),
                        "email",
                        "username",
                        self.forms.email,
                    ),
                    self.refused.shown(),
                    form_pieces::submitting(speech::said("reset-ask"), self.asking, ()),
                ),
            ),
            self.forms.turning("back-to-sign-in", Form::SignIn),
        )
    }
}
