use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::accounts::service;
use crate::accounts::sign_in::{Form, Forms, form_pieces};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Setting up the instance: the first account signs up with the code the instance printed,
/// and becomes its operator once signed in.
#[derive(Clone, Copy)]
pub(super) struct SetUpForm {
    forms: Forms,
    name: RwSignal<String>,
    password: RwSignal<String>,
    code: RwSignal<String>,
    refused: Refused,
    setting_up: Act,
}

impl SetUpForm {
    pub(super) fn among(forms: Forms) -> Self {
        let name = RwSignal::new(String::new());
        let password = RwSignal::new(String::new());
        let code = RwSignal::new(String::new());
        let refused = Refused::new();
        let setting_up = Act::new(move |(), _: Here| {
            let (email, named, typed, logged) = (
                forms.email.get_untracked(),
                name.get_untracked(),
                password.get_untracked(),
                code.get_untracked(),
            );
            form_pieces::asked(refused, async move {
                service::sign_up(&email, &named, &typed, Some(&logged))
                    .await
                    .map(|()| {
                        forms.operator_code.set(Some(logged));
                        forms.turn_to(Form::EnterCode, None);
                    })
            })
        });

        Self {
            forms,
            name,
            password,
            code,
            refused,
            setting_up,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("set-up-heading")),
            html::p().class("hint").child(speech::said("set-up-hint")),
            form_pieces::form(
                move || self.setting_up.start(()),
                (
                    form_pieces::field(speech::said("set-up-code"), "text", "off", self.code),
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
                    form_pieces::submitting(speech::said("sign-up-confirm"), self.setting_up, ()),
                ),
            ),
            self.forms.turning("sign-in-instead", Form::SignIn),
        )
    }
}
