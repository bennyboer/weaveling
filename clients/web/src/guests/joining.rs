use std::collections::BTreeSet;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::accounts::{CurrentSession, SignInState};
use crate::copy_button::copy_button;
use crate::guests::consents;
use crate::guests::model::{InvitedTo, Joined, Subject};
use crate::guests::reading;
use crate::guests::service;
use crate::guests::ways_in::Shared;
use crate::http::ApiError;
use crate::moment;
use crate::problem;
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
    let asked = RwSignal::new(Asked::Asking);
    let joined = RwSignal::new(None::<Joined>);
    {
        let token = token.clone();
        task::spawn_local(async move {
            _ = asked.try_set(match service::invited_to(&token).await {
                Ok(Some(told)) => Asked::Told(told),
                Ok(None) => Asked::Nowhere,
                Err(failure) => Asked::Failed(failure),
            });
        });
    }

    (
        shell::masthead(None),
        html::main()
            .class("signing-in guest-page guest-invited")
            .child(move || {
                if let Some(joined) = joined.get() {
                    return joined_card(joined).into_any();
                }
                match asked.get() {
                    Asked::Asking => ().into_any(),
                    Asked::Failed(failure) => problem::problem(failure).into_any(),
                    Asked::Nowhere => {
                        nobody_let_in("guest-nowhere-title", "guest-nowhere").into_any()
                    }
                    Asked::Told(InvitedTo::AlreadyMember { project, subject }) => {
                        into_own_project(&project, &subject);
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
                            (
                                crate::guests::joining::shared(
                                    shared.shared_by,
                                    shared.subject_name,
                                    shared.open_until,
                                ),
                                for_an_account(token.clone(), asks_password, joined),
                            )
                                .into_any()
                        } else {
                            for_anyone(token.clone(), shared, asks_password, email, joined)
                                .into_any()
                        }
                    }
                }
            }),
    )
}

/// A link made for anyone: signed out where accounts are kept, the ways in to choose from;
/// signed in, joining as oneself or as a guest; where no accounts are kept, joining as a guest.
fn for_anyone(
    token: String,
    shared: Shared,
    asks_password: bool,
    email: Option<String>,
    joined: RwSignal<Option<Joined>>,
) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let signed_out = Memo::new(move |_| match session.state() {
        SignInState::Unknown => None,
        SignInState::SignedOut | SignInState::OwingSecondFactor(_) => Some(true),
        _ => Some(false),
    });
    let shared = StoredValue::new(shared);
    let token = StoredValue::new(token);
    let email = StoredValue::new(email);

    move || match signed_out.get() {
        None => ().into_any(),
        Some(true) => crate::guests::ways_in::ways_in(
            token.get_value(),
            shared.with_value(|held| Shared {
                shared_by: held.shared_by.clone(),
                subject_name: held.subject_name.clone(),
                open_until: held.open_until,
            }),
            asks_password,
            email.get_value(),
            joined,
        )
        .into_any(),
        Some(false) => (
            shared.with_value(|held| {
                crate::guests::joining::shared(
                    held.shared_by.clone(),
                    held.subject_name.clone(),
                    held.open_until,
                )
            }),
            crate::guests::joining::joining_form(
                token.get_value(),
                asks_password,
                email.get_value(),
                false,
                joined,
            ),
            crate::guests::joining::own_link_again(token.get_value()),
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
fn for_an_account(
    token: String,
    asks_password: bool,
    joined: RwSignal<Option<Joined>>,
) -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    move || match session.state() {
        SignInState::Unknown => ().into_any(),
        SignInState::SignedIn(_) => {
            joining_form(token.clone(), asks_password, None, true, joined).into_any()
        }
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
pub(crate) fn joining_form(
    token: String,
    asks_password: bool,
    invited_as: Option<String>,
    for_account: bool,
    joined: RwSignal<Option<Joined>>,
) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let signed_in_as = move || match session.state() {
        SignInState::SignedIn(account) => Some(account.name),
        _ => None,
    };
    let joining = RwSignal::new(if signed_in_as().is_some() {
        Joining::AsAccount
    } else {
        Joining::AsGuest
    });
    let password = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let email_hint = match invited_as {
        Some(_) => "guest-email-invited-hint",
        None => "guest-email-hint",
    };
    let email = RwSignal::new(invited_as.unwrap_or_default());
    let consents = RwSignal::new(BTreeSet::<&'static str>::new());
    let refused = RwSignal::new(None::<ApiError>);
    let joining_now = Action::new_local(move |as_whom: &Joining| {
        let token = token.clone();
        let as_whom = *as_whom;
        let password = asks_password.then(|| password.get_untracked());
        let (named, address) = (name.get_untracked(), email.get_untracked());
        refused.set(None);

        async move {
            let answered = match as_whom {
                Joining::AsGuest => {
                    let address = Some(address.trim().to_owned()).filter(|given| !given.is_empty());
                    let given = consents.with_untracked(|given| {
                        given.iter().map(|purpose| (*purpose).to_owned()).collect()
                    });
                    service::join_as_guest(&token, named.trim(), address, password, given).await
                }
                Joining::AsAccount => service::join_as_account(&token, password).await,
            };
            match answered {
                Ok(answer) => _ = joined.try_set(Some(answer)),
                Err(failure) => _ = refused.try_set(Some(failure)),
            }
        }
    });
    let submit = move || _ = joining_now.dispatch(joining.get_untracked());

    html::form()
        .class("joining")
        .on(ev::submit, move |event| {
            event.prevent_default();
            submit();
        })
        .child((
            asks_password.then(|| {
                field(
                    "guest-password",
                    Some("guest-password-hint"),
                    "password",
                    "off",
                    password,
                )
            }),
            move || match (joining.get(), signed_in_as()) {
                (Joining::AsAccount, Some(account_name)) => {
                    let mut told = FluentArgs::new();
                    told.set("name", account_name);
                    (
                        html::button()
                            .r#type("submit")
                            .class("primary")
                            .attr("aria-busy", move || {
                                joining_now.pending().get().then_some("true")
                            })
                            .child(speech::say_with("guest-as-yourself", &told)),
                        html::p()
                            .class("hint")
                            .child(speech::said("guest-as-yourself-hint")),
                        (!for_account).then(|| {
                            html::button()
                                .r#type("button")
                                .class("quiet")
                                .on(ev::click, move |_| joining.set(Joining::AsGuest))
                                .child(speech::said("guest-as-guest-instead"))
                        }),
                    )
                        .into_any()
                }
                _ => (
                    field("guest-name", Some("guest-name-hint"), "text", "name", name),
                    field("guest-email", Some(email_hint), "email", "email", email),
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
                        .attr("aria-busy", move || {
                            joining_now.pending().get().then_some("true")
                        })
                        .child(speech::said("guest-start")),
                )
                    .into_any(),
            },
            move || refused.get().map(problem::problem),
        ))
}

/// For a guest who joined on another device: their own link sent again to the address they joined with.
/// It answers alike whether the address is known or not, so nobody learns who joined.
pub(crate) fn own_link_again(token: String) -> impl IntoView {
    let asking = RwSignal::new(false);
    let email = RwSignal::new(String::new());
    let sent = RwSignal::new(false);
    let refused = RwSignal::new(None::<ApiError>);
    let sending = Action::new_local(move |_: &()| {
        let (token, address) = (token.clone(), email.get_untracked());
        refused.set(None);

        async move {
            match service::send_own_link_again(&token, address.trim()).await {
                Ok(()) => _ = sent.try_set(true),
                Err(failure) => _ = refused.try_set(Some(failure)),
            }
        }
    });

    html::section()
        .class("own-link-again")
        .child(move || match (asking.get(), sent.get()) {
            (false, _) => html::button()
                .r#type("button")
                .class("quiet")
                .on(ev::click, move |_| asking.set(true))
                .child(speech::said("guest-own-link-again"))
                .into_any(),
            (true, true) => html::p()
                .class("notice")
                .role("status")
                .child(speech::said("guest-own-link-on-its-way"))
                .into_any(),
            (true, false) => html::form()
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    _ = sending.dispatch(());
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
                            sending.pending().get().then_some("true")
                        })
                        .child(speech::said("guest-own-link-send")),
                    move || refused.get().map(problem::problem),
                ))
                .into_any(),
        })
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

/// Once joined: a guest's own link, to keep, and whether it was mailed too, and the way into what they read;
/// an account starts reading it as itself, and finds it again among what is shared with it.
fn joined_card(joined: Joined) -> impl IntoView {
    match joined.personal_link {
        Some(token) => {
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
                    copy_button("guest-copy-own-link", address),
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
        None => {
            let mut told = FluentArgs::new();
            told.set("subject", joined.subject_name.clone());
            (
                html::h1().child(joined.subject_name),
                html::p()
                    .class("notice")
                    .role("status")
                    .child(speech::say_with("guest-joined-as-yourself", &told)),
                html::p()
                    .class("hint")
                    .child(speech::said("guest-joined-as-yourself-hint")),
                html::a()
                    .class("button primary")
                    .attr(
                        "href",
                        route::shared_subject(joined.subject.kind(), joined.subject.id()),
                    )
                    .attr("rel", "external")
                    .child(speech::said("guest-start")),
            )
                .into_any()
        }
    }
}

/// A member of the project reads the subject in it, so the link leads them there instead of to joining.
/// The page is loaded anew, as the link's page lies outside the router's routes.
fn into_own_project(project: &str, subject: &Subject) {
    let Subject::ReadingCopy(copy) = subject;
    _ = window()
        .location()
        .replace(&route::reading_copy(project, copy));
}

/// A link that lets nobody in, telling neither who shared it nor what, as a link may have been passed on.
fn nobody_let_in(title: &'static str, told: &'static str) -> impl IntoView {
    (
        html::h1().child(speech::said(title)),
        html::p().class("hint").child(speech::said(told)),
    )
}
