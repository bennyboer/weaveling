use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::sign_in::Opening;
use crate::accounts::{CurrentSession, SigningUp};
use crate::guests::followed_link::FollowedLink;
use crate::shared::components::option_cards::OptionCard;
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
#[derive(Clone, Copy)]
pub(crate) struct WaysIn {
    link: FollowedLink,
    session: CurrentSession,
    way: RwSignal<Option<Way>>,
    /// The sign-in page's forms opened here, if any.
    opened: RwSignal<Option<Opening>>,
}

impl WaysIn {
    pub(crate) fn for_link(link: FollowedLink) -> Self {
        Self {
            link,
            session: expect_context::<CurrentSession>(),
            way: RwSignal::new(None),
            opened: RwSignal::new(None),
        }
    }

    pub(crate) fn view(self) -> impl IntoView {
        move || match self.opened.get() {
            Some(opening) => self.signing(opening).into_any(),
            None => (
                self.link.shared(),
                self.ways(),
                crate::guests::own_link_again::own_link_again(self.link.token.get_value()),
            )
                .into_any(),
        }
    }

    /// The sign-in page's forms, opened on this page, and a way back to the others.
    fn signing(self, opening: Opening) -> impl IntoView {
        (
            crate::accounts::sign_in::on_a_link(
                self.link
                    .shared
                    .with_value(|held| held.subject_name.clone()),
                opening,
            ),
            html::button()
                .r#type("button")
                .class("turning")
                .on(ev::click, move |_| self.opened.set(None))
                .child(speech::said("guest-another-way")),
        )
    }

    /// The ways in, each a card, the one chosen holding what it opens.
    fn ways(self) -> impl IntoView {
        html::fieldset().class("ways-in option-cards").child((
            html::legend().child(html::h2().child(speech::said("guest-how-to-read"))),
            self.card(Way::AsGuest, "guest-way-guest", "guest-way-guest-hint"),
            move || {
                (self.way.get() == Some(Way::AsGuest)).then(|| {
                    crate::shared::components::option_cards::within(
                        crate::guests::joining_form::joining_form(self.link, false),
                    )
                })
            },
            move || {
                (self.session.signing_up() == SigningUp::Open).then(|| {
                    (
                        self.card(
                            Way::WithANewAccount,
                            "guest-way-new-account",
                            "guest-way-new-account-hint",
                        ),
                        self.opening(
                            Way::WithANewAccount,
                            Opening::SigningUp,
                            "guest-way-sign-up",
                        ),
                    )
                })
            },
            self.card(
                Way::WithYourAccount,
                "guest-way-account",
                "guest-way-account-hint",
            ),
            self.opening(
                Way::WithYourAccount,
                Opening::SigningIn,
                "guest-way-sign-in",
            ),
        ))
    }

    /// A way in, as a card to choose with its name and what it means.
    fn card(self, this: Way, name: &'static str, hint: &'static str) -> impl IntoView {
        let way = self.way;

        crate::shared::components::option_cards::option_card(OptionCard {
            group: "way-in",
            chosen: Signal::derive(move || way.get() == Some(this)),
            unavailable: Signal::stored(false),
            choose: move || way.set(Some(this)),
            named: speech::said(name),
            hint: speech::said(hint),
        })
    }

    /// Under the card of an account's way, once chosen, the button that opens the sign-in page's forms there.
    fn opening(self, this: Way, opening: Opening, label: &'static str) -> impl IntoView {
        move || {
            (self.way.get() == Some(this)).then(|| {
                crate::shared::components::option_cards::within(
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .on(ev::click, move |_| self.opened.set(Some(opening)))
                        .child(speech::said(label)),
                )
            })
        }
    }
}
