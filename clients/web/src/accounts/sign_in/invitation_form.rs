use leptos::prelude::*;
use leptos::{IntoView, html};
use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::accounts::service;
use crate::accounts::sign_in::{Form, Forms, form_pieces};
use crate::invitations::service as invitations;
use crate::shared::browser::route;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

#[derive(Clone, Copy, PartialEq, Eq)]
enum InvitationAnswer {
    Accept,
    Decline,
}

/// Answering an invitation from its link: accepting signs up with a name and a password,
/// declining turns it down.
#[derive(Clone, Copy)]
pub(super) struct InvitationForm {
    forms: Forms,
    name: RwSignal<String>,
    password: RwSignal<String>,
    refused: Refused,
    answering: Act<InvitationAnswer>,
}

impl InvitationForm {
    pub(super) fn among(forms: Forms) -> Self {
        let navigate = hooks::use_navigate();
        let name = RwSignal::new(String::new());
        let password = RwSignal::new(String::new());
        let refused = Refused::new();
        let answering = Act::new(move |answer: InvitationAnswer, here: Here| {
            let (token, named, typed) = (
                forms.invitation.get_untracked().unwrap_or_default(),
                name.get_untracked(),
                password.get_untracked(),
            );
            let navigate = navigate.clone();
            form_pieces::asked(refused, async move {
                match answer {
                    InvitationAnswer::Accept => {
                        let account =
                            service::sign_up_by_invitation(&token, &named, &typed).await?;
                        if here.still() {
                            navigate(
                                route::WORKSPACE,
                                NavigateOptions {
                                    replace: true,
                                    ..Default::default()
                                },
                            );
                        }
                        forms.session.signed_in(account);

                        Ok(())
                    }
                    InvitationAnswer::Decline => invitations::decline_by_token(&token)
                        .await
                        .map(|()| forms.turn_to(Form::Declined, None)),
                }
            })
        });

        Self {
            forms,
            name,
            password,
            refused,
            answering,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("invitation-accept-heading")),
            html::p()
                .class("hint")
                .child(speech::said("invitation-accept-hint")),
            form_pieces::form(
                move || self.answering.start(InvitationAnswer::Accept),
                (
                    form_pieces::field(speech::said("sign-up-name"), "text", "name", self.name),
                    form_pieces::new_password_field(
                        speech::said("sign-in-password"),
                        self.password,
                    ),
                    form_pieces::password_hint(),
                    self.refused.shown(),
                    form_pieces::submitting(
                        speech::said("sign-up-confirm"),
                        self.answering,
                        InvitationAnswer::Accept,
                    ),
                ),
            ),
            form_pieces::turning_asking(
                speech::said("invitation-decline-instead"),
                self.answering,
                InvitationAnswer::Decline,
            ),
            self.forms.turning("sign-in-instead", Form::SignIn),
        )
    }
}

pub(super) fn declined_form(forms: Forms) -> impl IntoView {
    (
        html::h1().child(speech::said("invitation-declined-heading")),
        html::p()
            .class("hint")
            .child(speech::said("invitation-declined-hint")),
        forms.turning("sign-in-instead", Form::SignIn),
    )
}
