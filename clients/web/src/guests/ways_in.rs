use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::guests::model::Joined;
use crate::speech;

/// A way to read what a link shares, chosen by whoever follows it signed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    AsGuest,
    WithYourAccount,
}

/// What a link shares, as its page tells it above the ways in.
pub(crate) struct Shared {
    pub shared_by: Option<String>,
    pub subject_name: String,
    pub open_until: Option<time::OffsetDateTime>,
}

/// The ways in for whoever follows a link signed out where accounts are kept: as a guest, chosen at first,
/// holding the guest's form; or with their account, signing in on this page, under a line naming what is shared.
/// Once signed in, the link's page shows what a signed-in visitor sees.
pub(crate) fn ways_in(
    token: String,
    shared: Shared,
    asks_password: bool,
    email: Option<String>,
    joined: RwSignal<Option<Joined>>,
) -> impl IntoView {
    let way = RwSignal::new(Way::AsGuest);
    let signing_in = RwSignal::new(false);
    let token = StoredValue::new(token);
    let shared = StoredValue::new(shared);
    let email = StoredValue::new(email);

    move || {
        if signing_in.get() {
            let mut told = FluentArgs::new();
            told.set(
                "subject",
                shared.with_value(|held| held.subject_name.clone()),
            );
            (
                crate::accounts::sign_in::on_a_link(
                    html::p()
                        .class("for-a-link")
                        .child(speech::say_with("guest-sign-in-to-read", &told)),
                ),
                html::button()
                    .r#type("button")
                    .class("turning")
                    .on(ev::click, move |_| signing_in.set(false))
                    .child(speech::said("guest-another-way")),
            )
                .into_any()
        } else {
            (
                shared.with_value(|held| {
                    crate::guests::joining::shared(
                        held.shared_by.clone(),
                        held.subject_name.clone(),
                        held.open_until,
                    )
                }),
                html::fieldset().class("ways-in").child((
                    html::legend().child(html::h2().child(speech::said("guest-how-to-read"))),
                    crate::guests::ways_in::card(
                        way,
                        Way::AsGuest,
                        "guest-way-guest",
                        "guest-way-guest-hint",
                    ),
                    move || {
                        (way.get() == Way::AsGuest).then(|| {
                            html::div()
                                .class("within")
                                .child(crate::guests::joining::joining_form(
                                    token.get_value(),
                                    asks_password,
                                    email.get_value(),
                                    false,
                                    joined,
                                ))
                        })
                    },
                    crate::guests::ways_in::card(
                        way,
                        Way::WithYourAccount,
                        "guest-way-account",
                        "guest-way-account-hint",
                    ),
                    move || {
                        (way.get() == Way::WithYourAccount).then(|| {
                            html::div().class("within").child(
                                html::button()
                                    .r#type("button")
                                    .class("primary")
                                    .on(ev::click, move |_| signing_in.set(true))
                                    .child(speech::said("guest-way-sign-in")),
                            )
                        })
                    },
                )),
                crate::guests::joining::own_link_again(token.get_value()),
            )
                .into_any()
        }
    }
}

/// A way in, as a card to choose with its name and what it means.
fn card(way: RwSignal<Way>, this: Way, name: &'static str, hint: &'static str) -> impl IntoView {
    html::label()
        .class(move || {
            if way.get() == this {
                "way chosen"
            } else {
                "way"
            }
        })
        .child((
            html::input()
                .r#type("radio")
                .attr("name", "way-in")
                .prop("checked", move || way.get() == this)
                .on(ev::change, move |_| way.set(this)),
            html::span().child((
                html::b().child(speech::said(name)),
                html::small().child(speech::said(hint)),
            )),
        ))
}
