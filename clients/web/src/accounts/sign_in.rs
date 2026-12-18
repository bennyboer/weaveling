use accounts_contract::refused;
use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, component, ev, html, task};
use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::accounts::authenticator::{self, NoKey};
use crate::accounts::{
    CurrentSession, PreferredWay, SecondFactorInUse, SecondStepWay, SignInState, SignedInAccount,
    SigningUp, service,
};
use crate::act::{Act, Here};
use crate::http::ApiError;
use crate::icons::{self, Icon};
use crate::invitations::service as invitations;
use crate::problem::Refused;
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum InvitationAnswer {
    Accept,
    Decline,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CodeAsk {
    Confirm,
    SendAgain,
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
            Form::Declined => declined_form(self).into_any(),
            Form::EnterCode => CodeForm::among(self).view().into_any(),
            Form::AskReset => AskResetForm::among(self).view().into_any(),
            Form::Reset => ResetForm::among(self).view().into_any(),
            Form::SecondStep => AppStepForm::among(self).view().into_any(),
            Form::KeyStep => KeyStepForm::among(self).view().into_any(),
            Form::RecoveryStep => RecoveryStepForm::among(self).view().into_any(),
            Form::AnotherWay => another_way_form(self).into_any(),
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
            speech.say_with("code-sent", &args)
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
        turning(speech::said(label), move || self.turn_to(form, None))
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

        speech::say_with(key, &told)
    };

    (html::p().class("for-a-link").child(told), forms.view())
}

/// Signing in with an email and a password, or with a passkey where one is offered.
/// An account that is not verified yet is offered to enter its code.
#[derive(Clone, Copy)]
struct SignInForm {
    forms: Forms,
    password: RwSignal<String>,
    refused: Refused,
    signing_in: Act,
}

impl SignInForm {
    fn among(forms: Forms) -> Self {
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

            asked(refused, async move {
                let with = SigningInWith {
                    given: &given,
                    typed: &typed,
                    operating,
                };
                crate::accounts::sign_in::signed_in(forms, with, here, navigate).await
            })
        });

        Self {
            forms,
            password,
            refused,
            signing_in,
        }
    }

    fn view(self) -> impl IntoView {
        let (forms, session) = (self.forms, self.forms.session);

        (
            html::h1().child(speech::said("sign-in-heading")),
            forms.notice(),
            PasskeyOffer::to(session).view(),
            form(move || self.signing_in.start(()), self.fields()),
            forms.turning("reset-instead", Form::AskReset),
            move || {
                (session.signing_up() == SigningUp::Open)
                    .then(|| forms.turning("sign-up-instead", Form::SignUp))
            },
        )
    }

    fn fields(self) -> impl IntoView {
        (
            field(
                speech::said("sign-in-email"),
                "email",
                "username webauthn",
                self.forms.email,
            ),
            field(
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
            submitting(speech::said("sign-in-confirm"), self.signing_in, ()),
        )
    }
}

/// What signing in was asked with: the email, the password, and the operator code kept from setting up.
struct SigningInWith<'a> {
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
        let first = asked_form(&account);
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

/// Signing up with a name, an email and a password; a code is sent to the email to confirm it.
#[derive(Clone, Copy)]
struct SignUpForm {
    forms: Forms,
    name: RwSignal<String>,
    password: RwSignal<String>,
    refused: Refused,
    signing_up: Act,
}

impl SignUpForm {
    fn among(forms: Forms) -> Self {
        let name = RwSignal::new(String::new());
        let password = RwSignal::new(String::new());
        let refused = Refused::new();
        let signing_up = Act::new(move |(), _: Here| {
            let (email, named, typed) = (
                forms.email.get_untracked(),
                name.get_untracked(),
                password.get_untracked(),
            );
            asked(refused, async move {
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

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("sign-up-heading")),
            form(
                move || self.signing_up.start(()),
                (
                    field(speech::said("sign-up-name"), "text", "name", self.name),
                    field(
                        speech::said("sign-in-email"),
                        "email",
                        "email",
                        self.forms.email,
                    ),
                    new_password_field(speech::said("sign-in-password"), self.password),
                    password_hint(),
                    self.refused.shown(),
                    submitting(speech::said("sign-up-confirm"), self.signing_up, ()),
                ),
            ),
            self.forms.turning("sign-in-instead", Form::SignIn),
        )
    }
}

/// Setting up the instance: the first account signs up with the code the instance printed,
/// and becomes its operator once signed in.
#[derive(Clone, Copy)]
struct SetUpForm {
    forms: Forms,
    name: RwSignal<String>,
    password: RwSignal<String>,
    code: RwSignal<String>,
    refused: Refused,
    setting_up: Act,
}

impl SetUpForm {
    fn among(forms: Forms) -> Self {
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
            asked(refused, async move {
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

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("set-up-heading")),
            html::p().class("hint").child(speech::said("set-up-hint")),
            form(
                move || self.setting_up.start(()),
                (
                    field(speech::said("set-up-code"), "text", "off", self.code),
                    field(speech::said("sign-up-name"), "text", "name", self.name),
                    field(
                        speech::said("sign-in-email"),
                        "email",
                        "email",
                        self.forms.email,
                    ),
                    new_password_field(speech::said("sign-in-password"), self.password),
                    password_hint(),
                    self.refused.shown(),
                    submitting(speech::said("sign-up-confirm"), self.setting_up, ()),
                ),
            ),
            self.forms.turning("sign-in-instead", Form::SignIn),
        )
    }
}

/// Answering an invitation from its link: accepting signs up with a name and a password,
/// declining turns it down.
#[derive(Clone, Copy)]
struct InvitationForm {
    forms: Forms,
    name: RwSignal<String>,
    password: RwSignal<String>,
    refused: Refused,
    answering: Act<InvitationAnswer>,
}

impl InvitationForm {
    fn among(forms: Forms) -> Self {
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
            asked(refused, async move {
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

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("invitation-accept-heading")),
            html::p()
                .class("hint")
                .child(speech::said("invitation-accept-hint")),
            form(
                move || self.answering.start(InvitationAnswer::Accept),
                (
                    field(speech::said("sign-up-name"), "text", "name", self.name),
                    new_password_field(speech::said("sign-in-password"), self.password),
                    password_hint(),
                    self.refused.shown(),
                    submitting(
                        speech::said("sign-up-confirm"),
                        self.answering,
                        InvitationAnswer::Accept,
                    ),
                ),
            ),
            turning_asking(
                speech::said("invitation-decline-instead"),
                self.answering,
                InvitationAnswer::Decline,
            ),
            self.forms.turning("sign-in-instead", Form::SignIn),
        )
    }
}

fn declined_form(forms: Forms) -> impl IntoView {
    (
        html::h1().child(speech::said("invitation-declined-heading")),
        html::p()
            .class("hint")
            .child(speech::said("invitation-declined-hint")),
        forms.turning("sign-in-instead", Form::SignIn),
    )
}

/// Confirming the email with the code sent to it; a whole code is confirmed at once.
/// A new account on a link's page is then signed in with the password it chose.
#[derive(Clone, Copy)]
struct CodeForm {
    forms: Forms,
    code: RwSignal<String>,
    refused: Refused,
    verifying: Act<CodeAsk>,
}

impl CodeForm {
    fn among(forms: Forms) -> Self {
        let code = RwSignal::new(String::new());
        let refused = Refused::new();
        let verifying = Act::new(move |ask: CodeAsk, _: Here| {
            let (email, typed) = (forms.email.get_untracked(), code.get_untracked());
            asked(refused, async move {
                match ask {
                    CodeAsk::Confirm => {
                        crate::accounts::sign_in::verified(forms, code, &email, &typed).await
                    }
                    CodeAsk::SendAgain => service::send_code_again(&email).await.map(|()| {
                        code.set(String::new());
                        forms.notice.set(Some("code-sent-again"));
                    }),
                }
            })
        });
        Effect::new(move |_| {
            if is_whole(&code.get()) {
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

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("code-heading")),
            self.forms.sent_to(),
            self.forms.notice(),
            form(
                move || self.verifying.start(CodeAsk::Confirm),
                (
                    code_boxes(speech::said("code-field"), self.code),
                    self.refused.shown(),
                    submitting(
                        speech::said("code-confirm"),
                        self.verifying,
                        CodeAsk::Confirm,
                    ),
                ),
            ),
            turning_asking(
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

/// Asking to reset the password: a code is sent to the email.
#[derive(Clone, Copy)]
struct AskResetForm {
    forms: Forms,
    refused: Refused,
    asking: Act,
}

impl AskResetForm {
    fn among(forms: Forms) -> Self {
        let refused = Refused::new();
        let asking = Act::new(move |(), _: Here| {
            let email = forms.email.get_untracked();
            asked(refused, async move {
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

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("reset-heading")),
            form(
                move || self.asking.start(()),
                (
                    field(
                        speech::said("sign-in-email"),
                        "email",
                        "username",
                        self.forms.email,
                    ),
                    self.refused.shown(),
                    submitting(speech::said("reset-ask"), self.asking, ()),
                ),
            ),
            self.forms.turning("back-to-sign-in", Form::SignIn),
        )
    }
}

/// Resetting the password with the code sent to the email, or asking for another code.
#[derive(Clone, Copy)]
struct ResetForm {
    forms: Forms,
    code: RwSignal<String>,
    password: RwSignal<String>,
    refused: Refused,
    resetting: Act<CodeAsk>,
}

impl ResetForm {
    fn among(forms: Forms) -> Self {
        let code = RwSignal::new(String::new());
        let password = RwSignal::new(String::new());
        let refused = Refused::new();
        let resetting = Act::new(move |ask: CodeAsk, _: Here| {
            let (email, typed, chosen) = (
                forms.email.get_untracked(),
                code.get_untracked(),
                password.get_untracked(),
            );
            asked(refused, async move {
                match ask {
                    CodeAsk::Confirm => {
                        let reset = service::reset_password(&email, &typed, &chosen).await;
                        if matches!(&reset, Err(failed) if crate::http::refused_as(failed, refused::CODE_WRONG))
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

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("reset-heading")),
            self.forms.sent_to(),
            self.forms.notice(),
            form(
                move || self.resetting.start(CodeAsk::Confirm),
                (
                    code_boxes(speech::said("code-field"), self.code),
                    new_password_field(speech::said("reset-password"), self.password),
                    password_hint(),
                    self.refused.shown(),
                    submitting(
                        speech::said("reset-confirm"),
                        self.resetting,
                        CodeAsk::Confirm,
                    ),
                ),
            ),
            turning_asking(
                speech::said("code-again"),
                self.resetting,
                CodeAsk::SendAgain,
            ),
            self.forms.turning("back-to-sign-in", Form::SignIn),
        )
    }
}

/// Answering the second step with a code from the authenticator app; a whole code is answered at once.
#[derive(Clone, Copy)]
struct AppStepForm {
    forms: Forms,
    code: RwSignal<String>,
    refused: Refused,
    first_from_now_on: RwSignal<bool>,
    answering: Act,
}

impl AppStepForm {
    fn among(forms: Forms) -> Self {
        let code = RwSignal::new(String::new());
        let refused = Refused::new();
        let first_from_now_on = RwSignal::new(false);
        let answering = Act::new(move |(), _: Here| {
            let typed = code.get_untracked();
            let making_first = first_from_now_on.get_untracked();

            asked(refused, async move {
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
            if is_whole(&code.get()) {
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

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("sign-in-heading")),
            self.forms.owing_as(),
            form(
                move || self.answering.start(()),
                (
                    code_boxes(speech::said("second-step-code"), self.code),
                    first_from_now_on_box(self.forms, SecondStepWay::Totp, self.first_from_now_on),
                    self.refused.shown(),
                    submitting(speech::said("second-step-confirm"), self.answering, ()),
                ),
            ),
            self.forms.another_way(),
        )
    }
}

/// Signs in with a passkey alone.
/// It is offered when both this Weaveling instance and the browser support keys.
/// The browser shows all passkeys it holds for this site.
#[derive(Clone, Copy)]
struct PasskeyOffer {
    session: CurrentSession,
    refused: Refused,
    said: RwSignal<Option<&'static str>>,
    signing_in: Act,
}

impl PasskeyOffer {
    fn to(session: CurrentSession) -> Self {
        let refused = Refused::new();
        let said = RwSignal::new(None::<&'static str>);
        let signing_in = Act::new(move |(), _: Here| {
            said.set(None);
            let attempt = asked(
                refused,
                crate::accounts::sign_in::passkey_touched(session, said),
            );

            async move {
                attempt.await;
                if !matches!(session.state(), SignInState::SignedIn(_)) {
                    crate::accounts::sign_in::offering_in_the_address(session, refused);
                }
            }
        });
        let offer = Self {
            session,
            refused,
            said,
            signing_in,
        };
        offer.offer_in_the_address_once_keys_are_offered();
        on_cleanup(authenticator::stop_offering);

        offer
    }

    fn offered(self) -> bool {
        self.session.keys_offered() && authenticator::supported()
    }

    fn offer_in_the_address_once_keys_are_offered(self) {
        let offered = StoredValue::new(false);
        Effect::new(move || {
            if self.offered() && !offered.get_value() {
                offered.set_value(true);
                crate::accounts::sign_in::offering_in_the_address(self.session, self.refused);
            }
        });
    }

    fn view(self) -> impl IntoView {
        move || {
            self.offered().then(|| {
                html::section().class("passkey-offered").child((
                    html::button()
                        .r#type("button")
                        .class("passkey")
                        .attr("aria-busy", move || self.signing_in.busy())
                        .on(ev::click, move |_| self.signing_in.start(()))
                        .child((
                            icons::mark(Icon::Key),
                            html::span().child(speech::said("passkey-sign-in")),
                        )),
                    said_hint(self.said),
                    self.refused.shown(),
                    html::p()
                        .class("divider")
                        .child(speech::said("passkey-or-password")),
                ))
            })
        }
    }
}

/// Asks the browser for a passkey and signs in with the one touched; one not touched is said.
async fn passkey_touched(
    session: CurrentSession,
    said: RwSignal<Option<&'static str>>,
) -> Result<(), ApiError> {
    let (signing_in, asked) = service::begin_signing_in_with_passkey().await?;
    let touch = match authenticator::touched(&asked).await {
        Ok(touch) => touch,
        Err(NoKey::Cancelled | NoKey::HeldAlready) => {
            said.set(Some("passkey-not-touched"));
            return Ok(());
        }
        Err(NoKey::Failed) => {
            said.set(Some("passkey-failed"));
            return Ok(());
        }
    };
    let account = service::sign_in_with_passkey(signing_in, touch).await?;
    session.signed_in(account);

    Ok(())
}

/// Offers the browser's passkeys for this site among the suggestions for the address field.
/// Signs in as soon as one is picked.
/// A browser that holds no passkeys shows nothing.
fn offering_in_the_address(session: CurrentSession, refused: Refused) {
    task::spawn_local(async move {
        if !authenticator::offerable().await {
            return;
        }
        let Ok((signing_in, asked)) = service::begin_signing_in_with_passkey().await else {
            return;
        };
        let Ok(touch) = authenticator::offered(&asked).await else {
            return;
        };
        match service::sign_in_with_passkey(signing_in, touch).await {
            Ok(account) => session.signed_in(account),
            Err(failed) => refused.tell(failed),
        }
    });
}

fn said_hint(said: RwSignal<Option<&'static str>>) -> impl IntoView {
    move || {
        said.get().map(|message| {
            html::p()
                .class("hint")
                .role("status")
                .child(speech::said(message))
        })
    }
}

/// Asks the user to touch one of the account's keys.
/// The browser's own dialog opens only when the user asks for it.
/// This way, someone who wants to use another way is not interrupted.
#[derive(Clone, Copy)]
struct KeyStepForm {
    forms: Forms,
    refused: Refused,
    said: RwSignal<Option<&'static str>>,
    first_from_now_on: RwSignal<bool>,
    answering: Act,
}

impl KeyStepForm {
    fn among(forms: Forms) -> Self {
        let refused = Refused::new();
        let said = RwSignal::new(None::<&'static str>);
        let first_from_now_on = RwSignal::new(false);
        let answering = Act::new(move |(), _: Here| {
            said.set(None);
            let making_first = first_from_now_on.get_untracked();

            asked(
                refused,
                crate::accounts::sign_in::key_touched(forms, said, making_first),
            )
        });

        Self {
            forms,
            refused,
            said,
            first_from_now_on,
            answering,
        }
    }

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("sign-in-heading")),
            self.forms.owing_as(),
            html::section().class("key-asked").child((
                icons::mark(Icon::Key),
                html::p().child(speech::said("second-step-key-touch")),
                said_hint(self.said),
                self.refused.shown(),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .attr("aria-busy", move || self.answering.busy())
                    .on(ev::click, move |_| self.answering.start(()))
                    .child(speech::said("second-step-key-use")),
                first_from_now_on_box(self.forms, SecondStepWay::Key, self.first_from_now_on),
            )),
            self.forms.another_way(),
        )
    }
}

/// Answers the second step with a key touched; one not touched is said.
async fn key_touched(
    forms: Forms,
    said: RwSignal<Option<&'static str>>,
    making_first: bool,
) -> Result<(), ApiError> {
    let asked = service::begin_answering_with_key()
        .await
        .map_err(|failed| forms.ran_out_or(failed))?;
    let touch = match authenticator::touched(&asked).await {
        Ok(touch) => touch,
        Err(NoKey::Cancelled | NoKey::HeldAlready) => {
            said.set(Some("second-step-key-not-touched"));
            return Ok(());
        }
        Err(NoKey::Failed) => {
            said.set(Some("second-step-key-failed"));
            return Ok(());
        }
    };
    let account = service::answer_with_key(touch)
        .await
        .map_err(|failed| forms.ran_out_or(failed))?;
    if making_first {
        _ = service::choose_preferred_way(PreferredWay::Chosen(SecondStepWay::Key)).await;
    }
    forms.session.signed_in(account);

    Ok(())
}

/// Offers to ask this way first from now on.
/// It is shown only when another way is currently asked first.
/// The choice is saved only after the step succeeds.
fn first_from_now_on_box(
    forms: Forms,
    way: SecondStepWay,
    checked: RwSignal<bool>,
) -> impl IntoView {
    forms
        .owed()
        .is_some_and(|owed| owed.asked_way != way)
        .then(|| {
            html::label().class("first-from-now-on").child((
                html::input()
                    .r#type("checkbox")
                    .prop("checked", move || checked.get())
                    .on(ev::change, move |event| {
                        checked.set(event_target_checked(&event))
                    }),
                html::span().child(speech::said("second-step-first-from-now-on")),
            ))
        })
}

/// Lists every way that can answer the account's second step.
/// The way that is asked first is marked, and recovery codes come last.
fn another_way_form(forms: Forms) -> impl IntoView {
    let owed = forms.owed();
    let way = move |form: Form, title: &'static str, hint: &'static str, first: bool| {
        html::li().child(
            html::button()
                .r#type("button")
                .class("way")
                .on(ev::click, move |_| forms.turn_to(form, None))
                .child((
                    html::span().class("title").child(speech::said(title)),
                    html::span().class("hint").child(speech::said(if first {
                        "another-way-asked-first"
                    } else {
                        hint
                    })),
                )),
        )
    };
    let asked_way = owed.map(|owed| owed.asked_way);

    (
        html::h1().child(speech::said("another-way-heading")),
        forms.owing_as(),
        html::p()
            .class("hint")
            .child(speech::said("another-way-hint")),
        html::ul().class("other-ways").child((
            owed.is_some_and(|owed| owed.answered_by_key).then(|| {
                way(
                    Form::KeyStep,
                    "another-way-key",
                    "another-way-key-hint",
                    asked_way == Some(SecondStepWay::Key),
                )
            }),
            owed.is_none_or(|owed| owed.answered_by_totp).then(|| {
                way(
                    Form::SecondStep,
                    "another-way-app",
                    "another-way-app-hint",
                    asked_way == Some(SecondStepWay::Totp),
                )
            }),
            way(
                Form::RecoveryStep,
                "another-way-recovery",
                "another-way-recovery-hint",
                false,
            ),
        )),
    )
}

/// The form for the way the second step is asked first, as the server reported it.
fn asked_form(account: &SignedInAccount) -> Form {
    if matches!(account.second_factor, Some(factor) if factor.asked_way == SecondStepWay::Key) {
        return Form::KeyStep;
    }

    Form::SecondStep
}

/// Answering the second step with one of the recovery codes.
#[derive(Clone, Copy)]
struct RecoveryStepForm {
    forms: Forms,
    typed: RwSignal<String>,
    refused: Refused,
    answering: Act,
}

impl RecoveryStepForm {
    fn among(forms: Forms) -> Self {
        let typed = RwSignal::new(String::new());
        let refused = Refused::new();
        let answering = Act::new(move |(), _: Here| {
            let given = typed.get_untracked();

            asked(refused, async move {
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

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("sign-in-heading")),
            self.forms.owing_as(),
            form(
                move || self.answering.start(()),
                (
                    self.code_field(),
                    html::small()
                        .class("hint")
                        .child(speech::said("second-step-recovery-hint")),
                    self.refused.shown(),
                    submitting(speech::said("second-step-confirm"), self.answering, ()),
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

const CODE_LENGTH: usize = 6;

pub(crate) fn code_boxes(
    label: impl Fn() -> String + Send + Sync + 'static,
    code: RwSignal<String>,
) -> impl IntoView {
    let focused = RwSignal::new(false);

    html::label().class("field").child((
        html::span().child(label),
        html::div().class("code-boxes").child((
            html::input()
                .r#type("text")
                .attr("inputmode", "numeric")
                .attr("autocomplete", "one-time-code")
                .required(true)
                .prop("value", move || code.get())
                .on(ev::input, move |event| {
                    code.set(digits_of(&event_target_value(&event)))
                })
                .on(ev::focus, move |_| focused.set(true))
                .on(ev::blur, move |_| focused.set(false)),
            (0..CODE_LENGTH)
                .map(|place| {
                    html::span()
                        .class("code-box")
                        .class(("next", move || focused.get() && code.get().len() == place))
                        .attr("aria-hidden", "true")
                        .child(move || code.get().chars().nth(place).map(String::from))
                })
                .collect_view(),
        )),
    ))
}

fn digits_of(typed: &str) -> String {
    typed
        .chars()
        .filter(char::is_ascii_digit)
        .take(CODE_LENGTH)
        .collect()
}

pub(crate) fn is_whole(code: &str) -> bool {
    code.len() == CODE_LENGTH
}

fn asked(
    refused: Refused,
    answer: impl Future<Output = Result<(), ApiError>> + 'static,
) -> impl Future<Output = ()> + 'static {
    refused.clear();

    async move {
        if let Err(failed) = answer.await {
            refused.tell(failed);
        }
    }
}

fn form(submit: impl Fn() + 'static, fields: impl IntoView + 'static) -> impl IntoView {
    html::form()
        .on(ev::submit, move |event| {
            event.prevent_default();
            submit();
        })
        .child(fields)
}

fn submitting<T: Clone + PartialEq + Send + Sync + 'static>(
    label: impl Fn() -> String + Send + Sync + 'static,
    act: Act<T>,
    about: T,
) -> impl IntoView {
    html::button()
        .r#type("submit")
        .class("primary")
        .attr("aria-busy", move || act.busy_on(&about))
        .child(label)
}

fn turning_asking<T: Clone + PartialEq + Send + Sync + 'static>(
    label: impl Fn() -> String + Send + Sync + 'static,
    act: Act<T>,
    about: T,
) -> impl IntoView {
    let pressed = about.clone();

    html::button()
        .r#type("button")
        .class("turning")
        .attr("aria-busy", move || act.busy_on(&pressed))
        .on(ev::click, move |_| act.start(about.clone()))
        .child(label)
}

fn turning(
    label: impl Fn() -> String + Send + Sync + 'static,
    turn: impl Fn() + 'static,
) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("turning")
        .on(ev::click, move |_| turn())
        .child(label)
}

fn field(
    label: impl Fn() -> String + Send + Sync + 'static,
    kind: &'static str,
    autocomplete: &'static str,
    value: RwSignal<String>,
) -> impl IntoView {
    html::label().class("field").child((
        html::span().child(label),
        html::input()
            .r#type(kind)
            .attr("autocomplete", autocomplete)
            .required(true)
            .prop("value", move || value.get())
            .on(ev::input, move |event| {
                value.set(event_target_value(&event))
            }),
    ))
}

fn new_password_field(
    label: impl Fn() -> String + Send + Sync + 'static,
    value: RwSignal<String>,
) -> impl IntoView {
    field(label, "password", "new-password", value)
}

fn password_hint() -> impl IntoView {
    html::small()
        .class("hint")
        .child(speech::said("sign-up-password-hint"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_digits_count_in_a_code_however_it_was_pasted() {
        // expect: spaces and letters are dropped from a code
        assert_eq!(digits_of("123 456"), "123456");
        assert_eq!(digits_of("12ab34"), "1234");
        // and: digits past the sixth
        assert_eq!(
            digits_of("1234567"),
            "123456",
            "a code is six digits, and a seventh is a slip of the finger"
        );
    }

    #[test]
    fn a_code_is_whole_at_six_digits_and_not_before() {
        // expect: five digits are not a whole code and six are
        assert!(!is_whole("12345"));
        assert!(is_whole("123456"));
    }
}
