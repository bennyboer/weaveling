/// The list of the second step's ways, to pick another than the one asked.
mod another_way;
/// The form that answers the second step with a code from the authenticator app.
mod app_step_form;
/// The form that asks for a code to reset the password.
mod ask_reset_form;
/// The six boxes a code is typed into, shared with the Security page.
pub(crate) mod code_boxes;
/// The form that confirms the email with the code sent to it.
mod code_form;
/// The pieces every form on the sign-in page is drawn with.
mod form_pieces;
/// The form that answers an invitation from its link.
mod invitation_form;
/// The form that answers the second step with a key.
mod key_step_form;
/// The offer to sign in with a passkey alone.
mod passkey_offer;
/// The form that answers the second step with a recovery code.
mod recovery_step_form;
/// The form that resets the password with the code sent to the email.
mod reset_form;
/// The form that sets up this Weaveling instance.
mod set_up_form;
/// The form that signs in with an email and a password.
mod sign_in_form;
/// The form that signs up with a name, an email and a password.
mod sign_up_form;

use accounts_contract::refused;
use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, component, ev, html};
use leptos_router::hooks;

use crate::accounts::sign_in::app_step_form::AppStepForm;
use crate::accounts::sign_in::ask_reset_form::AskResetForm;
use crate::accounts::sign_in::code_form::CodeForm;
use crate::accounts::sign_in::invitation_form::InvitationForm;
use crate::accounts::sign_in::key_step_form::KeyStepForm;
use crate::accounts::sign_in::recovery_step_form::RecoveryStepForm;
use crate::accounts::sign_in::reset_form::ResetForm;
use crate::accounts::sign_in::set_up_form::SetUpForm;
use crate::accounts::sign_in::sign_in_form::SignInForm;
use crate::accounts::sign_in::sign_up_form::SignUpForm;
use crate::accounts::{
    CurrentSession, SecondFactorInUse, SecondStepWay, SignInState, SignedInAccount,
};
use crate::http::ApiError;
use crate::route;
use crate::shell;
use crate::speech;
use crate::speech::Speech;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    SignIn,
    SignUp,
    SetUp,
    Accept,
    Declined,
    EnterCode,
    AskReset,
    Reset,
    SecondStep,
    KeyStep,
    RecoveryStep,
    AnotherWay,
}

/// Where the sign-in page's forms open on a link's page: at signing up, or at signing in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    SigningUp,
    SigningIn,
}

/// The forms that sign in, sign up, set up the instance, answer an invitation, reset a password
/// and answer the second step: which one shows, and what they share as one turns to the next.
#[derive(Clone, Copy)]
struct Forms {
    session: CurrentSession,
    form: RwSignal<Form>,
    email: RwSignal<String>,
    notice: RwSignal<Option<&'static str>>,
    invitation: RwSignal<Option<String>>,
    operator_code: RwSignal<Option<String>>,
    confirmed: RwSignal<bool>,
    on_a_link: bool,
    password_chosen: RwSignal<Option<String>>,
}

impl Forms {
    /// The forms on the sign-in page, opened at the invitation or the set-up its address asks for.
    fn on_their_page() -> Self {
        let location = hooks::use_location();
        let pathname = location.pathname.get_untracked();
        let invitation = (pathname == route::INVITATION)
            .then(|| {
                location
                    .hash
                    .get_untracked()
                    .trim_start_matches('#')
                    .to_owned()
            })
            .filter(|token| !token.is_empty());
        let opened = if invitation.is_some() {
            Form::Accept
        } else if pathname == route::SETUP {
            Form::SetUp
        } else {
            Form::SignIn
        };
        let forms = Self::opened_at(opened, false);
        forms.invitation.set(invitation);

        forms
    }

    /// The forms on a link's page, opened where asked.
    fn on_a_link(opening: Opening) -> Self {
        let opened = match opening {
            Opening::SigningUp => Form::SignUp,
            Opening::SigningIn => Form::SignIn,
        };

        Self::opened_at(opened, true)
    }

    /// The forms opened at `opened`, or at the second step where one is owed.
    fn opened_at(opened: Form, on_a_link: bool) -> Self {
        let session = expect_context::<CurrentSession>();
        let owing = match session.state() {
            SignInState::OwingSecondFactor(account) => Some(account),
            _ => None,
        };

        Self {
            session,
            form: RwSignal::new(owing.as_ref().map_or(opened, asked_form)),
            email: RwSignal::new(owing.map(|account| account.email).unwrap_or_default()),
            notice: RwSignal::new(None),
            invitation: RwSignal::new(None),
            operator_code: RwSignal::new(None),
            confirmed: RwSignal::new(false),
            on_a_link,
            password_chosen: RwSignal::new(None),
        }
    }

    fn turn_to(self, form: Form, notice: Option<&'static str>) {
        self.notice.set(notice);
        self.form.set(form);
    }

    /// The second step this session still has to complete, as reported for the account.
    fn owed(self) -> Option<SecondFactorInUse> {
        match self.session.state.get_untracked() {
            SignInState::OwingSecondFactor(account) => account.second_factor,
            _ => None,
        }
    }

    /// Hands on a failure of the second step; where the step ran out, the forms turn back to signing in.
    fn ran_out_or(self, failed: ApiError) -> ApiError {
        if crate::http::refused_as(&failed, refused::NOT_SIGNED_IN) {
            self.turn_to(Form::SignIn, Some("second-step-ran-out"));
        }

        failed
    }

    fn view(self) -> impl IntoView {
        move || match self.form.get() {
            Form::SignIn => SignInForm::among(self).view().into_any(),
            Form::SignUp => SignUpForm::among(self).view().into_any(),
            Form::SetUp => SetUpForm::among(self).view().into_any(),
            Form::Accept => InvitationForm::among(self).view().into_any(),
            Form::Declined => invitation_form::declined_form(self).into_any(),
            Form::EnterCode => CodeForm::among(self).view().into_any(),
            Form::AskReset => AskResetForm::among(self).view().into_any(),
            Form::Reset => ResetForm::among(self).view().into_any(),
            Form::SecondStep => AppStepForm::among(self).view().into_any(),
            Form::KeyStep => KeyStepForm::among(self).view().into_any(),
            Form::RecoveryStep => RecoveryStepForm::among(self).view().into_any(),
            Form::AnotherWay => another_way::another_way_form(self).into_any(),
        }
    }

    fn notice(self) -> impl IntoView {
        move || {
            self.notice.get().map(|message| {
                html::p()
                    .class("notice")
                    .role("status")
                    .child(speech::said(message))
            })
        }
    }

    fn sent_to(self) -> impl IntoView {
        let speech = expect_context::<Speech>();

        html::p().class("sent-to").child(move || {
            let mut args = FluentArgs::new();
            args.set("email", self.email.get());
            speech.say_with_args("code-sent", &args)
        })
    }

    fn owing_as(self) -> impl IntoView {
        html::p().class("sent-to").child((
            move || self.email.get(),
            " · ",
            html::button()
                .r#type("button")
                .class("turning inline")
                .on(ev::click, move |_| {
                    self.session.sign_out();
                    self.turn_to(Form::SignIn, None);
                })
                .child(speech::said("second-step-not-you")),
        ))
    }

    fn another_way(self) -> impl IntoView {
        self.turning("second-step-another-way", Form::AnotherWay)
    }

    /// A button that turns to another form.
    fn turning(self, label: &'static str, form: Form) -> impl IntoView {
        form_pieces::turning(speech::said(label), move || self.turn_to(form, None))
    }
}

#[component]
pub fn SignInPage() -> impl IntoView {
    (
        shell::masthead(None),
        html::main()
            .class("signing-in")
            .child(Forms::on_their_page().view()),
    )
}

/// The sign-in page's forms on the page of a link to a reading copy, opened where asked,
/// under a line saying that the shared subject is read as oneself once signed in or up.
/// Whoever signs in stays on the link's page, which then shows what a signed-in visitor sees,
/// so a second factor owed is asked here too, and no welcome follows a first sign-in.
/// A new account is signed in as soon as its code is confirmed, with the password it chose.
pub fn on_a_link(subject_name: String, opening: Opening) -> impl IntoView {
    let forms = Forms::on_a_link(opening);
    let told = move || {
        let mut told = FluentArgs::new();
        told.set("subject", subject_name.clone());
        let key = match forms.form.get() {
            Form::SignUp | Form::EnterCode => "guest-sign-up-to-read",
            _ => "guest-sign-in-to-read",
        };

        speech::say_with_args(key, &told)
    };

    (html::p().class("for-a-link").child(told), forms.view())
}

/// The form for the way the second step is asked first, as the server reported it.
fn asked_form(account: &SignedInAccount) -> Form {
    if matches!(account.second_factor, Some(factor) if factor.asked_way == SecondStepWay::Key) {
        return Form::KeyStep;
    }

    Form::SecondStep
}
