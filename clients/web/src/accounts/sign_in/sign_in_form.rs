use accounts_contract::refused;
use leptos::prelude::*;
use leptos::{IntoView, html};
use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::accounts::sign_in::passkey_offer::PasskeyOffer;
use crate::accounts::sign_in::{Form, Forms, form_pieces};
use crate::accounts::{SigningUp, service};
use crate::shared::browser::route;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Signing in with an email and a password, or with a passkey where one is offered.
/// An account that is not verified yet is offered to enter its code.
#[derive(Clone, Copy)]
pub(super) struct SignInForm {
    forms: Forms,
    password: RwSignal<String>,
    refused: Refused,
    signing_in: Act,
}

impl SignInForm {
    pub(super) fn among(forms: Forms) -> Self {
        let password = RwSignal::new(String::new());
        let refused = Refused::new();
        let navigate = hooks::use_navigate();
        let signing_in = Act::new(move |(), here: Here| {
            let (given, typed, operating) = (
                forms.email.get_untracked(),
                password.get_untracked(),
                forms.operator_code.get_untracked(),
            );
            let navigate = navigate.clone();

            form_pieces::asked(refused, async move {
                let with = SigningInWith {
                    given: &given,
                    typed: &typed,
                    operating,
                };
                crate::accounts::sign_in::sign_in_form::signed_in(forms, with, here, navigate).await
            })
        });

        Self {
            forms,
            password,
            refused,
            signing_in,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        let (forms, session) = (self.forms, self.forms.session);

        (
            html::h1().child(speech::said("sign-in-heading")),
            forms.notice(),
            PasskeyOffer::to(session).view(),
            form_pieces::form(move || self.signing_in.start(()), self.fields()),
            forms.turning("reset-instead", Form::AskReset),
            move || {
                (session.signing_up() == SigningUp::Open)
                    .then(|| forms.turning("sign-up-instead", Form::SignUp))
            },
        )
    }

    fn fields(self) -> impl IntoView {
        (
            form_pieces::field(
                speech::said("sign-in-email"),
                "email",
                "username webauthn",
                self.forms.email,
            ),
            form_pieces::field(
                speech::said("sign-in-password"),
                "password",
                "current-password",
                self.password,
            ),
            self.refused.shown(),
            move || {
                self.refused
                    .is(refused::NOT_VERIFIED)
                    .then(|| self.forms.turning("code-enter", Form::EnterCode))
            },
            form_pieces::submitting(speech::said("sign-in-confirm"), self.signing_in, ()),
        )
    }
}

/// What signing in was asked with: the email, the password, and the operator code kept from setting up.
pub(super) struct SigningInWith<'a> {
    given: &'a str,
    typed: &'a str,
    operating: Option<String>,
}

/// Signs in with the email and password given; an account that owes a second step turns to it,
/// an operator code kept from setting up makes the account the operator,
/// and a first sign-in after the code was confirmed goes on to the welcome.
async fn signed_in(
    forms: Forms,
    with: SigningInWith<'_>,
    here: Here,
    navigate: impl Fn(&str, NavigateOptions),
) -> Result<(), ApiError> {
    let session = forms.session;
    let mut account = service::sign_in(with.given, with.typed).await?;
    if account.owes_second_factor {
        let first = crate::accounts::sign_in::asked_form(&account);
        session.owes_second_factor(account);
        forms.turn_to(first, None);
        return Ok(());
    }
    if let Some(code) = with.operating
        && service::become_operator(&code).await.is_ok()
    {
        account.operator = true;
        if here.still() {
            navigate(route::INSTANCE_ACCOUNTS, NavigateOptions::default());
        }
    } else if forms.confirmed.get_untracked()
        && !forms.on_a_link
        && (session.keys_offered() || session.totp_offered())
        && here.still()
    {
        navigate(&route::welcomed(), NavigateOptions::default());
    }
    session.signed_in(account);

    Ok(())
}
