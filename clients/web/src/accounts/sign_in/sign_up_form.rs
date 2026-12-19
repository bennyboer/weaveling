use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::accounts::service;
use crate::accounts::sign_in::{Form, Forms, form_pieces};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Signing up with a name, an email and a password; a code is sent to the email to confirm it.
#[derive(Clone, Copy)]
pub(super) struct SignUpForm {
    forms: Forms,
    name: RwSignal<String>,
    password: RwSignal<String>,
    refused: Refused,
    signing_up: Act,
}

impl SignUpForm {
    pub(super) fn among(forms: Forms) -> Self {
        let name = RwSignal::new(String::new());
        let password = RwSignal::new(String::new());
        let refused = Refused::new();
        let signing_up = Act::new(move |(), _: Here| {
            let (email, named, typed) = (
                forms.email.get_untracked(),
                name.get_untracked(),
                password.get_untracked(),
            );
            form_pieces::asked(refused, async move {
                service::sign_up(&email, &named, &typed, None)
                    .await
                    .map(|()| {
                        if forms.on_a_link {
                            forms.password_chosen.set(Some(typed));
                        }
                        forms.turn_to(Form::EnterCode, None)
                    })
            })
        });

        Self {
            forms,
            name,
            password,
            refused,
            signing_up,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("sign-up-heading")),
            form_pieces::form(
                move || self.signing_up.start(()),
                (
                    form_pieces::field(speech::said("sign-up-name"), "text", "name", self.name),
                    form_pieces::field(
                        speech::said("sign-in-email"),
                        "email",
                        "email",
                        self.forms.email,
                    ),
                    form_pieces::new_password_field(
                        speech::said("sign-in-password"),
                        self.password,
                    ),
                    form_pieces::password_hint(),
                    self.refused.shown(),
                    form_pieces::submitting(speech::said("sign-up-confirm"), self.signing_up, ()),
                ),
            ),
            self.forms.turning("sign-in-instead", Form::SignIn),
        )
    }
}
