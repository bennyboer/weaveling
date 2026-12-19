use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::security::overview::Overview;
use crate::accounts::security::password_asking::Asked;
use crate::accounts::{PreferredWay, SecondFactorInUse, SecondStepWay, service};
use crate::shared::browser::moment;
use crate::shared::components::blocks;
use crate::shared::networking::act::{Act, Here};
use crate::speech;

/// How many recovery codes are drawn at once.
const RECOVERY_CODES: u64 = 10;

/// The card that says whether a second step is asked after the password.
/// When more than one way answers it, the card also lets the account choose which is asked first.
pub(super) fn second_step_card(
    overview: Overview,
    factor: Option<SecondFactorInUse>,
) -> impl IntoView {
    blocks::card(
        "second-step",
        (
            html::h2().child(speech::said("security-second-step")),
            html::p().class("status").child(match factor {
                Some(factor) => speech::say_with(
                    "security-second-step-on",
                    &[("when", moment::human_time(factor.since).into())],
                ),
                None => speech::say("security-second-step-off"),
            }),
            factor.is_none().then(|| {
                html::p()
                    .class("hint")
                    .child(speech::said("security-second-step-hint"))
            }),
            factor
                .filter(|factor| factor.answered_by_totp && factor.answered_by_key)
                .map(|factor| preferred_way_choice(overview, factor)),
        ),
    )
}

/// The card that says how many recovery codes are left, with a button to draw new ones.
/// Drawing asks for the password right in the card.
pub(super) fn codes_card(overview: Overview, factor: SecondFactorInUse) -> impl IntoView {
    let left = factor.recovery_codes_left;

    blocks::card(
        "codes",
        (
            html::h2().child(speech::said("security-codes")),
            blocks::usage(
                speech::say_with("security-codes-left", &[("left", left.to_string().into())]),
                left as u64,
                Some(RECOVERY_CODES),
                || speech::say("security-codes"),
            ),
            move || match overview.asking.get() {
                Some(Asked::Drawing) => Some(overview.drawing().into_any()),
                _ => Some(
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| overview.ask(Some(Asked::Drawing)))
                        .child(speech::said("two-step-draw-codes"))
                        .into_any(),
                ),
            },
        ),
    )
}

/// Lets the account choose which way of the second step is asked first.
/// It is shown only when more than one way can answer the second step.
fn preferred_way_choice(overview: Overview, factor: SecondFactorInUse) -> impl IntoView {
    let (session, refused) = (overview.session, overview.refused);
    let choosing = Act::new(move |way: PreferredWay, _: Here| {
        refused.clear();

        async move {
            match service::choose_preferred_way(way).await {
                Ok(()) => session.look_again(),
                Err(failed) => refused.tell(failed),
            }
        }
    });
    let option = move |way: PreferredWay, title: &'static str, hint: &'static str| {
        html::label().class("option").child((
            html::input()
                .r#type("radio")
                .attr("name", "preferred-way")
                .prop("checked", factor.preferred_way == way)
                .on(ev::change, move |_| choosing.start(way)),
            html::span().child((
                html::span().class("title").child(speech::said(title)),
                html::span().class("hint").child(speech::said(hint)),
            )),
        ))
    };

    html::fieldset().class("preferred-way").child((
        html::legend().child(speech::said("security-preferred-way")),
        option(
            PreferredWay::Chosen(SecondStepWay::Key),
            "security-preferred-key",
            "security-preferred-key-hint",
        ),
        option(
            PreferredWay::Chosen(SecondStepWay::Totp),
            "security-preferred-app",
            "security-preferred-app-hint",
        ),
        option(
            PreferredWay::LastUsed,
            "security-preferred-last-used",
            "security-preferred-last-used-hint",
        ),
    ))
}
