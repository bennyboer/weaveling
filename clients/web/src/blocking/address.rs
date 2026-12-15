use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::{CurrentSession, SignInState};
use crate::act::{Act, Here};
use crate::blocking::blocked::Whose;
use crate::blocking::service;
use crate::blocks;
use crate::http::ApiError;
use crate::problem;
use crate::route;
use crate::shell;
use crate::speech;

/// The public page where an address sees what it blocks, without an account.
/// Without a token it asks for a link to be mailed to the address;
/// behind the link mailed, it lists what the address blocks, each with Allow again.
pub fn blocked_address_page(token: String) -> impl IntoView {
    let shown = if token.is_empty() {
        crate::blocking::address::asking().into_any()
    } else {
        crate::blocking::address::listed(token).into_any()
    };

    (shell::masthead(None), shown)
}

/// Asks for the link, then says it was mailed, alike for every address.
fn asking() -> impl IntoView {
    let email = RwSignal::new(String::new());
    let mailed_to = RwSignal::new(None::<String>);
    let refused = RwSignal::new(None::<ApiError>);
    let mailing = Act::new(move |(), _: Here| {
        let to = email.get_untracked();
        refused.set(None);

        async move {
            match service::mail_address_link(&to).await {
                Ok(()) => _ = mailed_to.try_set(Some(to)),
                Err(failure) => _ = refused.try_set(Some(failure)),
            }
        }
    });

    html::main()
        .class("signing-in blocked-address")
        .child(move || match mailed_to.get() {
            None => crate::blocking::address::asking_form(email, mailing, refused).into_any(),
            Some(to) => {
                crate::blocking::address::mailed(to, mailed_to, mailing, refused).into_any()
            }
        })
}

fn asking_form(
    email: RwSignal<String>,
    mailing: Act,
    refused: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    (
        html::h1().child(speech::said("blocked-address-title")),
        html::p()
            .class("hint")
            .child(speech::said("blocked-address-hint")),
        html::form()
            .on(ev::submit, move |event| {
                event.prevent_default();
                mailing.start(());
            })
            .child((
                html::label().class("field").child((
                    html::span().child(speech::said("blocked-address-email")),
                    html::input()
                        .r#type("email")
                        .attr("autocomplete", "email")
                        .required(true)
                        .prop("value", move || email.get())
                        .on(ev::input, move |event| {
                            email.set(event_target_value(&event))
                        }),
                )),
                move || refused.get().map(problem::problem),
                html::button()
                    .r#type("submit")
                    .class("primary")
                    .attr("aria-busy", move || mailing.busy())
                    .child(speech::said("blocked-address-ask")),
            )),
        html::p().class("hint account-instead").child((
            speech::said("blocked-address-account"),
            " ",
            html::a()
                .attr("href", route::BLOCKED)
                .child(speech::said("blocked-address-sign-in")),
        )),
    )
}

/// Says the link was mailed, naming the address typed, whether or not it blocks anything.
fn mailed(
    to: String,
    mailed_to: RwSignal<Option<String>>,
    mailing: Act,
    refused: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    (
        html::h1().child(speech::said("blocked-address-mailed-title")),
        html::p()
            .class("hint")
            .child(speech::say_about("blocked-address-mailed", "address", &to)),
        html::p()
            .class("hint")
            .child(speech::said("blocked-address-mailed-nothing")),
        move || refused.get().map(problem::problem),
        html::div().class("answers").child((
            html::button()
                .r#type("button")
                .attr("aria-busy", move || mailing.busy())
                .on(ev::click, move |_| mailing.start(()))
                .child(speech::said("blocked-address-mail-again")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    refused.set(None);
                    mailed_to.set(None);
                })
                .child(speech::said("blocked-address-another")),
        )),
    )
}

/// What the address the token stands for blocks; a link run out or cut short says so.
fn listed(token: String) -> impl IntoView {
    let token = StoredValue::new(token);
    let nowhere = RwSignal::new(false);

    move || {
        if nowhere.get() {
            return crate::blocking::address::run_out().into_any();
        }

        blocks::page(
            "blocked blocked-address",
            speech::said("blocked-address-listed-title"),
            Some("blocked-address-listed-lead"),
            (),
            (
                crate::blocking::blocked::blocked_projects(Whose::Address { token, nowhere }),
                crate::blocking::address::handing_over(token),
            ),
        )
        .into_any()
    }
}

/// For an account signed in, offers to keep the address's blocks with it, then leads to its own.
fn handing_over(token: StoredValue<String>) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let refused = RwSignal::new(None::<ApiError>);
    let handing = Act::new(move |(), here: Here| {
        let token = token.get_value();
        refused.set(None);

        async move {
            match service::hand_address_blocks_over(&token).await {
                Ok(()) if here.still() => _ = window().location().assign(route::BLOCKED),
                Ok(()) => {}
                Err(failure) => _ = refused.try_set(Some(failure)),
            }
        }
    });

    move || {
        let SignInState::SignedIn(account) = session.state() else {
            return None;
        };

        Some(blocks::card(
            "hand-over",
            (
                html::h2().child(speech::said("blocked-address-hand-over")),
                html::p().class("hint").child(speech::say_about(
                    "blocked-address-hand-over-hint",
                    "address",
                    &account.email,
                )),
                move || refused.get().map(problem::problem),
                html::button()
                    .r#type("button")
                    .attr("aria-busy", move || handing.busy())
                    .on(ev::click, move |_| handing.start(()))
                    .child(speech::said("blocked-address-hand-over-confirm")),
            ),
        ))
    }
}

/// A link run out, or not whole: it asks for a new one, the page loaded anew without the token.
fn run_out() -> impl IntoView {
    html::main().class("signing-in blocked-address").child((
        html::h1().child(speech::said("blocked-address-nowhere-title")),
        html::p()
            .class("hint")
            .child(speech::said("blocked-address-nowhere")),
        html::a()
            .class("button primary")
            .attr("href", route::BLOCKED_ADDRESS)
            .attr("rel", "external")
            .child(speech::said("blocked-address-ask-anew")),
    ))
}
