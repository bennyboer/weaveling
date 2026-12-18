use std::collections::BTreeSet;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::accounts::{CurrentSession, SignInState};
use crate::guests::consents;
use crate::guests::model::{InvitedTo, Joined, Subject};
use crate::guests::reading;
use crate::guests::service;
use crate::guests::ways_in::{Shared, WaysIn};
use crate::http::ApiError;
use crate::moment;
use crate::problem;
use crate::problem::Refused;
use crate::route;
use crate::shell;
use crate::speech;

/// What the page holds of the link: nothing yet, what it leads to, or that it leads nowhere.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Asking,
    Told(InvitedTo),
    Nowhere,
    Failed(ApiError),
}

/// How whoever follows the link joins: as a guest, or as the account signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Joining {
    AsGuest,
    AsAccount,
}

/// The page a link to a reading copy leads to, signed in or not: what it leads to and who shares it,
/// joining as a guest, under a name, or as oneself; only as oneself where the link was made for an account;
/// or, where the link lets nobody in, only that.
pub fn invited_page(token: String) -> impl IntoView {
    InvitedPage::of_link(token).view()
}

/// The page a link leads to, as `invited_page` tells: what the link leads to, once asked, and the guest once joined.
#[derive(Clone, Copy)]
struct InvitedPage {
    token: StoredValue<String>,
    asked: RwSignal<Asked>,
    joined: RwSignal<Option<Joined>>,
}

impl InvitedPage {
    fn of_link(token: String) -> Self {
        let page = Self {
            token: StoredValue::new(token),
            asked: RwSignal::new(Asked::Asking),
            joined: RwSignal::new(None),
        };
        page.ask_where_it_leads();

        page
    }

    fn ask_where_it_leads(self) {
        let token = self.token.get_value();
        task::spawn_local(async move {
            _ = self.asked.try_set(match service::invited_to(&token).await {
                Ok(Some(told)) => Asked::Told(told),
                Ok(None) => Asked::Nowhere,
                Err(failure) => Asked::Failed(failure),
            });
        });
    }

    fn view(self) -> impl IntoView {
        (
            shell::masthead(None),
            html::main()
                .class("signing-in guest-page guest-invited")
                .child(move || match self.joined.get() {
                    Some(joined) => joined_card(joined).into_any(),
                    None => self.shown().into_any(),
                }),
        )
    }

    /// What the link leads to, as it was told.
    fn shown(self) -> AnyView {
        match self.asked.get() {
            Asked::Asking => ().into_any(),
            Asked::Failed(failure) => problem::problem(failure).into_any(),
            Asked::Nowhere => nobody_let_in("guest-nowhere-title", "guest-nowhere").into_any(),
            Asked::Told(InvitedTo::AlreadyMember { project, subject }) => {
                crate::guests::joining::into_own_project(&project, &subject);
                ().into_any()
            }
            Asked::Told(InvitedTo::Full) => {
                nobody_let_in("guest-full-title", "guest-full").into_any()
            }
            Asked::Told(InvitedTo::Closed) => {
                nobody_let_in("guest-closed-title", "guest-closed").into_any()
            }
            Asked::Told(InvitedTo::Open {
                shared_by,
                subject_name,
                open_until,
                asks_password,
                email,
                for_account,
            }) => {
                let shared = Shared {
                    shared_by,
                    subject_name,
                    open_until,
                };
                if for_account {
                    let link =
                        FollowedLink::of(self.token, shared, asks_password, None, self.joined);
                    (link.shared(), for_an_account(link)).into_any()
                } else {
                    let link =
                        FollowedLink::of(self.token, shared, asks_password, email, self.joined);
                    for_anyone(link).into_any()
                }
            }
        }
    }
}

/// A link that lets someone in, as its page holds it: its token, what it shares, whether it asks a password,
/// the address it was made for, if any, and the guest once joined.
#[derive(Clone, Copy)]
pub(crate) struct FollowedLink {
    pub(crate) token: StoredValue<String>,
    pub(crate) shared: StoredValue<Shared>,
    asks_password: bool,
    invited_as: StoredValue<Option<String>>,
    joined: RwSignal<Option<Joined>>,
}

impl FollowedLink {
    fn of(
        token: StoredValue<String>,
        shared: Shared,
        asks_password: bool,
        invited_as: Option<String>,
        joined: RwSignal<Option<Joined>>,
    ) -> Self {
        Self {
            token,
            shared: StoredValue::new(shared),
            asks_password,
            invited_as: StoredValue::new(invited_as),
            joined,
        }
    }

    /// Who shares it and what, and until when it is open.
    pub(crate) fn shared(self) -> impl IntoView {
        self.shared.with_value(|held| {
            crate::guests::joining::shared(
                held.shared_by.clone(),
                held.subject_name.clone(),
                held.open_until,
            )
        })
    }
}

/// A link made for anyone: signed out where accounts are kept, the ways in to choose from;
/// signed in, joining as oneself or as a guest; where no accounts are kept, joining as a guest.
fn for_anyone(link: FollowedLink) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let signed_out = Memo::new(move |_| match session.state() {
        SignInState::Unknown => None,
        SignInState::SignedOut | SignInState::OwingSecondFactor(_) => Some(true),
        _ => Some(false),
    });

    move || match signed_out.get() {
        None => ().into_any(),
        Some(true) => untrack(|| WaysIn::for_link(link)).view().into_any(),
        Some(false) => (
            link.shared(),
            crate::guests::joining::joining_form(link, false),
            crate::guests::joining::own_link_again(link.token.get_value()),
        )
            .into_any(),
    }
}

/// Who shares it and what, and until when it is open.
pub(crate) fn shared(
    shared_by: Option<String>,
    subject_name: String,
    open_until: Option<time::OffsetDateTime>,
) -> impl IntoView {
    let from = move || match &shared_by {
        Some(by) => {
            let mut told = FluentArgs::new();
            told.set("by", by.clone());
            speech::say_with("guest-shared-by", &told)
        }
        None => speech::say("guest-shared"),
    };
    let open = move || match open_until {
        Some(until) => {
            let mut told = FluentArgs::new();
            told.set("day", moment::human_day(until));
            speech::say_with("guest-open-until", &told)
        }
        None => speech::say("guest-open"),
    };

    html::div().class("shared").child((
        html::p().class("hint").child(from),
        html::h1().child(subject_name),
        html::p().class("chip open").child(open),
    ))
}

/// A link made for an account: joining as itself once signed in; signed out, only asked to sign in,
/// as the notice that brought the link waits in the account's notifications.
fn for_an_account(link: FollowedLink) -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    move || match session.state() {
        SignInState::Unknown => ().into_any(),
        SignInState::SignedIn(_) => joining_form(link, true).into_any(),
        _ => (
            html::p()
                .class("hint")
                .child(speech::said("guest-for-account")),
            html::a()
                .class("button primary")
                .attr("href", route::WORKSPACE)
                .child(speech::said("guest-for-account-sign-in")),
        )
            .into_any(),
    }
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
                        service::join_as_guest(&token, named.trim(), address, password, given).await
                    }
                    Joining::AsAccount => service::join_as_account(&token, password).await,
                };
                match answered {
                    Ok(answer) if answer.personal_link.is_none() => {
                        crate::guests::joining::into_reading_as_yourself(&answer)
                    }
                    Ok(answer) => _ = link.joined.try_set(Some(answer)),
                    Err(failure) => refused.tell(failure),
                }
            }
        });
        let signed_in = matches!(session.state(), SignInState::SignedIn(_));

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
                    field(
                        "guest-password",
                        Some("guest-password-hint"),
                        "password",
                        "off",
                        self.password,
                    )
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
        let mut told = FluentArgs::new();
        told.set("name", account_name);

        (
            html::button()
                .r#type("submit")
                .class("primary")
                .attr("aria-busy", move || self.busy())
                .child(speech::say_with("guest-as-yourself", &told)),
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
            field("guest-name", Some("guest-name-hint"), "text", "name", name),
            field(
                "guest-email",
                Some(self.email_hint),
                "email",
                "email",
                email,
            ),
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

/// For a guest who joined on another device: their own link sent again to the address they joined with.
/// It answers alike whether the address is known or not, so nobody learns who joined.
pub(crate) fn own_link_again(token: String) -> impl IntoView {
    OwnLinkAgain::for_link(token).view()
}

/// Sending one's own link again, as `own_link_again` tells: whether it is asked for, the address, and whether it went.
#[derive(Clone, Copy)]
struct OwnLinkAgain {
    asking: RwSignal<bool>,
    email: RwSignal<String>,
    sent: RwSignal<bool>,
    refused: Refused,
    sending: Action<(), ()>,
}

impl OwnLinkAgain {
    fn for_link(token: String) -> Self {
        let token = StoredValue::new(token);
        let email = RwSignal::new(String::new());
        let sent = RwSignal::new(false);
        let refused = Refused::new();

        Self {
            asking: RwSignal::new(false),
            email,
            sent,
            refused,
            sending: Action::new_local(move |(): &()| {
                let (token, address) = (token.get_value(), email.get_untracked());
                refused.clear();

                async move {
                    match service::send_own_link_again(&token, address.trim()).await {
                        Ok(()) => _ = sent.try_set(true),
                        Err(failure) => refused.tell(failure),
                    }
                }
            }),
        }
    }

    fn view(self) -> impl IntoView {
        html::section().class("own-link-again").child(move || {
            match (self.asking.get(), self.sent.get()) {
                (false, _) => html::button()
                    .r#type("button")
                    .class("quiet")
                    .on(ev::click, move |_| self.asking.set(true))
                    .child(speech::said("guest-own-link-again"))
                    .into_any(),
                (true, true) => html::p()
                    .class("notice")
                    .role("status")
                    .child(speech::said("guest-own-link-on-its-way"))
                    .into_any(),
                (true, false) => self.form().into_any(),
            }
        })
    }

    fn form(self) -> impl IntoView {
        let email = self.email;

        html::form()
            .on(ev::submit, move |event| {
                event.prevent_default();
                _ = self.sending.dispatch(());
            })
            .child((
                field(
                    "guest-own-link-again-email",
                    Some("guest-own-link-again-hint"),
                    "email",
                    "email",
                    email,
                ),
                html::button()
                    .r#type("submit")
                    .disabled(move || email.with(|given| given.trim().is_empty()))
                    .attr("aria-busy", move || {
                        self.sending.pending().get().then_some("true")
                    })
                    .child(speech::said("guest-own-link-send")),
                self.refused.shown(),
            ))
    }
}

/// A field of the form, its label and, below it, a hint.
fn field(
    label: &'static str,
    hint: Option<&'static str>,
    kind: &'static str,
    autocomplete: &'static str,
    value: RwSignal<String>,
) -> impl IntoView {
    html::label().class("field").child((
        html::span().child(speech::said(label)),
        html::input()
            .r#type(kind)
            .attr("autocomplete", autocomplete)
            .prop("value", move || value.get())
            .on(ev::input, move |event| {
                value.set(event_target_value(&event))
            }),
        hint.map(|hint| html::span().class("hint").child(speech::said(hint))),
    ))
}

/// Once a guest joined: their own link, to keep, and whether it was mailed too, and the way into what they read.
fn joined_card(joined: Joined) -> impl IntoView {
    let Some(token) = joined.personal_link else {
        return ().into_any();
    };
    let address = format!(
        "{}{}",
        window().location().origin().unwrap_or_default(),
        route::personal_link(&token)
    );

    (
        html::h1().child(speech::said("guest-own-link-title")),
        html::p()
            .class("hint")
            .child(speech::said("guest-own-link")),
        html::div().class("own-link").child((
            html::input()
                .r#type("text")
                .attr("readonly", "")
                .attr("aria-label", speech::said("guest-own-link-label"))
                .prop("value", address.clone()),
            crate::copy_button::copy_button("guest-copy-own-link", address),
        )),
        joined.mailed.then(|| {
            html::p()
                .class("notice")
                .role("status")
                .child(speech::said("guest-own-link-mailed"))
        }),
        reading::into_reading("guest-start", None),
    )
        .into_any()
}

/// An account that joined starts reading at once, as itself, where it finds the subject again among what is shared with it.
/// The page is loaded anew, as the link's page lies outside the router's routes, and the link is left behind.
fn into_reading_as_yourself(joined: &Joined) {
    _ = window().location().replace(&route::shared_subject(
        joined.subject.kind(),
        joined.subject.id(),
    ));
}

/// A member of the project reads the subject in it, so the link leads them there instead of to joining.
/// The page is loaded anew, as the link's page lies outside the router's routes.
fn into_own_project(project: &str, subject: &Subject) {
    let Subject::ReadingCopy(copy) = subject;
    _ = window()
        .location()
        .replace(&route::reading_copy(project, copy));
}

/// A link that lets nobody in, telling neither who shares it nor what, as a link may have been passed on.
fn nobody_let_in(title: &'static str, told: &'static str) -> impl IntoView {
    (
        html::h1().child(speech::said(title)),
        html::p().class("hint").child(speech::said(told)),
    )
}
