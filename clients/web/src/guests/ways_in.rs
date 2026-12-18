use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::sign_in::Opening;
use crate::accounts::{CurrentSession, SigningUp};
use crate::guests::model::Joined;
use crate::speech;

/// A way to read what a link shares, chosen by whoever follows it signed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    AsGuest,
    WithANewAccount,
    WithYourAccount,
}

/// What a link shares, as its page tells it above the ways in.
pub(crate) struct Shared {
    pub shared_by: Option<String>,
    pub subject_name: String,
    pub open_until: Option<time::OffsetDateTime>,
}

/// The ways in for whoever follows a link signed out where accounts are kept, none chosen at first,
/// so all of them are in sight: as a guest, holding the guest's form; with a new account, where signing up is open; or with their account.
/// Signing up and signing in happen on this page, under a line naming what is shared.
/// Once signed in, the link's page shows what a signed-in visitor sees.
pub(crate) fn ways_in(
    token: String,
    shared: Shared,
    asks_password: bool,
    email: Option<String>,
    joined: RwSignal<Option<Joined>>,
) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let way = RwSignal::new(None::<Way>);
    let opened = RwSignal::new(None::<Opening>);
    let token = StoredValue::new(token);
    let shared = StoredValue::new(shared);
    let email = StoredValue::new(email);

    move || match opened.get() {
        Some(opening) => (
            crate::accounts::sign_in::on_a_link(
                shared.with_value(|held| held.subject_name.clone()),
                opening,
            ),
            html::button()
                .r#type("button")
                .class("turning")
                .on(ev::click, move |_| opened.set(None))
                .child(speech::said("guest-another-way")),
        )
            .into_any(),
        None => (
            shared.with_value(|held| {
                crate::guests::joining::shared(
                    held.shared_by.clone(),
                    held.subject_name.clone(),
                    held.open_until,
                )
            }),
            html::fieldset().class("ways-in option-cards").child((
                html::legend().child(html::h2().child(speech::said("guest-how-to-read"))),
                crate::guests::ways_in::card(
                    way,
                    Way::AsGuest,
                    "guest-way-guest",
                    "guest-way-guest-hint",
                ),
                move || {
                    (way.get() == Some(Way::AsGuest)).then(|| {
                        crate::option_cards::within(crate::guests::joining::joining_form(
                            token.get_value(),
                            asks_password,
                            email.get_value(),
                            false,
                            joined,
                        ))
                    })
                },
                move || {
                    (session.signing_up() == SigningUp::Open).then(|| {
                        (
                            crate::guests::ways_in::card(
                                way,
                                Way::WithANewAccount,
                                "guest-way-new-account",
                                "guest-way-new-account-hint",
                            ),
                            crate::guests::ways_in::opening(
                                way,
                                Way::WithANewAccount,
                                opened,
                                Opening::SigningUp,
                                "guest-way-sign-up",
                            ),
                        )
                    })
                },
                crate::guests::ways_in::card(
                    way,
                    Way::WithYourAccount,
                    "guest-way-account",
                    "guest-way-account-hint",
                ),
                crate::guests::ways_in::opening(
                    way,
                    Way::WithYourAccount,
                    opened,
                    Opening::SigningIn,
                    "guest-way-sign-in",
                ),
            )),
            crate::guests::joining::own_link_again(token.get_value()),
        )
            .into_any(),
    }
}

/// A way in, as a card to choose with its name and what it means.
fn card(
    way: RwSignal<Option<Way>>,
    this: Way,
    name: &'static str,
    hint: &'static str,
) -> impl IntoView {
    crate::option_cards::option_card(
        "way-in",
        Signal::derive(move || way.get() == Some(this)),
        Signal::stored(false),
        move || way.set(Some(this)),
        speech::said(name),
        speech::said(hint),
    )
}

/// Under the card of an account's way, once chosen, the button that opens the sign-in page's forms there.
fn opening(
    way: RwSignal<Option<Way>>,
    this: Way,
    opened: RwSignal<Option<Opening>>,
    opening: Opening,
    label: &'static str,
) -> impl IntoView {
    move || {
        (way.get() == Some(this)).then(|| {
            crate::option_cards::within(
                html::button()
                    .r#type("button")
                    .class("primary")
                    .on(ev::click, move |_| opened.set(Some(opening)))
                    .child(speech::said(label)),
            )
        })
    }
}
