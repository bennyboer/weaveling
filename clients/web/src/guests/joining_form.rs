use std::collections::BTreeSet;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::{CurrentSession, SignInState};
use crate::guests::consents;
use crate::guests::followed_link::FollowedLink;
use crate::guests::model::Joined;
use crate::guests::service;
use crate::guests::service::JoiningAsGuest;
use crate::shared::browser::route;
use crate::shared::components::forms;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// How whoever follows the link joins: as a guest, or as the account signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Joining {
    AsGuest,
    AsAccount,
}

/// Joining: a password where the link asks one; then a name and perhaps an address, as a guest,
/// or, for an account signed in, as itself, unless it would rather join as a guest.
/// A link made for an address fills that address in, to be kept, changed or cleared.
/// A link made for an account offers no joining as a guest.
pub(crate) fn joining_form(link: FollowedLink, for_account: bool) -> impl IntoView {
    JoiningForm::for_link(link, for_account).view()
}

/// The form a link is joined through, as `joining_form` tells.
#[derive(Clone, Copy)]
struct JoiningForm {
    asks_password: bool,
    for_account: bool,
    session: CurrentSession,
    joining: RwSignal<Joining>,
    password: RwSignal<String>,
    name: RwSignal<String>,
    email: RwSignal<String>,
    email_hint: &'static str,
    consents: RwSignal<BTreeSet<&'static str>>,
    refused: Refused,
    joining_now: Action<Joining, ()>,
}

impl JoiningForm {
    fn for_link(link: FollowedLink, for_account: bool) -> Self {
        let session = expect_context::<CurrentSession>();
        let invited_as = link.invited_as.get_value();
        let password = RwSignal::new(String::new());
        let name = RwSignal::new(String::new());
        let email = RwSignal::new(invited_as.clone().unwrap_or_default());
        let consents = RwSignal::new(BTreeSet::<&'static str>::new());
        let refused = Refused::new();
        let asks_password = link.asks_password;
        let joining_now = Action::new_local(move |as_whom: &Joining| {
            let token = link.token.get_value();
            let as_whom = *as_whom;
            let password = asks_password.then(|| password.get_untracked());
            let (named, address) = (name.get_untracked(), email.get_untracked());
            let given: Vec<String> = consents.with_untracked(|given| {
                given.iter().map(|purpose| (*purpose).to_owned()).collect()
            });
            refused.clear();

            async move {
                let answered = match as_whom {
                    Joining::AsGuest => {
                        let address =
                            Some(address.trim().to_owned()).filter(|given| !given.is_empty());
                        service::join_as_guest(JoiningAsGuest {
                            token,
                            name: named.trim().to_owned(),
                            email: address,
                            password,
                            consents: given,
                        })
                        .await
                    }
                    Joining::AsAccount => service::join_as_account(&token, password).await,
                };
                crate::guests::joining_form::once_answered(answered, link, refused);
            }
        });
        let signed_in = matches!(untrack(|| session.state()), SignInState::SignedIn(_));

        Self {
            asks_password,
            for_account,
            session,
            joining: RwSignal::new(if signed_in {
                Joining::AsAccount
            } else {
                Joining::AsGuest
            }),
            password,
            name,
            email,
            email_hint: match invited_as {
                Some(_) => "guest-email-invited-hint",
                None => "guest-email-hint",
            },
            consents,
            refused,
            joining_now,
        }
    }

    /// The name of the account signed in, if any.
    fn signed_in_as(self) -> Option<String> {
        match self.session.state() {
            SignInState::SignedIn(account) => Some(account.name),
            _ => None,
        }
    }

    fn join(self) {
        self.joining_now.dispatch(self.joining.get_untracked());
    }

    fn busy(self) -> Option<&'static str> {
        self.joining_now.pending().get().then_some("true")
    }

    fn view(self) -> impl IntoView {
        html::form()
            .class("joining")
            .on(ev::submit, move |event| {
                event.prevent_default();
                self.join();
            })
            .child((
                self.asks_password.then(|| {
                    Field {
                        label: "guest-password",
                        hint: Some("guest-password-hint"),
                        kind: "password",
                        autocomplete: "off",
                        value: self.password,
                    }
                    .view()
                }),
                move || match (self.joining.get(), self.signed_in_as()) {
                    (Joining::AsAccount, Some(account_name)) => {
                        self.as_yourself(account_name).into_any()
                    }
                    _ => self.as_a_guest().into_any(),
                },
                self.refused.shown(),
            ))
    }

    /// Joining as the account signed in, or as a guest instead where the link allows it.
    fn as_yourself(self, account_name: String) -> impl IntoView {
        let as_yourself = speech::say_with("guest-as-yourself", &[("name", account_name.into())]);

        (
            html::button()
                .r#type("submit")
                .class("primary")
                .attr("aria-busy", move || self.busy())
                .child(as_yourself),
            html::p()
                .class("hint")
                .child(speech::said("guest-as-yourself-hint")),
            (!self.for_account).then(|| {
                html::button()
                    .r#type("button")
                    .class("quiet")
                    .on(ev::click, move |_| self.joining.set(Joining::AsGuest))
                    .child(speech::said("guest-as-guest-instead"))
            }),
        )
    }

    /// Joining as a guest: a name, perhaps an address, and with an address what may be mailed to it.
    fn as_a_guest(self) -> impl IntoView {
        let (name, email, consents) = (self.name, self.email, self.consents);

        (
            Field {
                label: "guest-name",
                hint: Some("guest-name-hint"),
                kind: "text",
                autocomplete: "name",
                value: name,
            }
            .view(),
            Field {
                label: "guest-email",
                hint: Some(self.email_hint),
                kind: "email",
                autocomplete: "email",
                value: email,
            }
            .view(),
            move || {
                email.with(|given| !given.trim().is_empty()).then(|| {
                    (
                        consents::asked_on_joining(consents::MENTIONS_BY_MAIL, consents),
                        consents::asked_on_joining(consents::INVITE_AGAIN, consents),
                    )
                })
            },
            html::button()
                .r#type("submit")
                .class("primary")
                .disabled(move || name.with(|named| named.trim().is_empty()))
                .attr("aria-busy", move || self.busy())
                .child(speech::said("guest-start")),
        )
    }
}

/// A field of the form, its label and, below it, a hint.
pub(crate) struct Field {
    pub(crate) label: &'static str,
    pub(crate) hint: Option<&'static str>,
    /// The kind of input, such as text, email or password.
    pub(crate) kind: &'static str,
    pub(crate) autocomplete: &'static str,
    pub(crate) value: RwSignal<String>,
}

impl Field {
    pub(crate) fn view(self) -> impl IntoView {
        let value = self.value;
        let hint = forms::hint_id();

        html::label().class("field").child((
            html::span().child(speech::said(self.label)),
            html::input()
                .r#type(self.kind)
                .attr("aria-describedby", self.hint.map(|_| hint.clone()))
                .attr("autocomplete", self.autocomplete)
                .prop("value", move || value.get())
                .on(ev::input, move |event| {
                    value.set(event_target_value(&event))
                }),
            self.hint.map(|told| {
                html::span()
                    .class("hint")
                    .id(hint)
                    .child(speech::said(told))
            }),
        ))
    }
}

/// Once joining is answered: an account starts reading at once, a guest is shown their own link,
/// and a refusal is told in the form.
fn once_answered(answered: Result<Joined, ApiError>, link: FollowedLink, refused: Refused) {
    match answered {
        Ok(answer) => {
            if answer.personal_link.is_none() {
                crate::guests::joining_form::into_reading_as_yourself(&answer);
                return;
            }
            _ = link.joined.try_set(Some(answer));
        }
        Err(failure) => refused.tell(failure),
    }
}

/// An account that joined starts reading at once, as itself, where it finds the subject again among what is shared with it.
/// The page is loaded anew, as the link's page lies outside the router's routes, and the link is left behind.
fn into_reading_as_yourself(joined: &Joined) {
    _ = window().location().replace(&route::shared_subject(
        joined.subject.kind(),
        joined.subject.id(),
    ));
}
