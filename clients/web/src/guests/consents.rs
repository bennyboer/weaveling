use std::collections::BTreeSet;

use guests_contract::purpose;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::service;
use crate::shared::components::forms;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::components::quiet_note::QuietNote;
use crate::speech;

/// A consent a guest gives for one purpose, and the words it is asked and told in:
/// a box on the joining page, and an item in the guest's menu turned on or off.
#[derive(Clone, Copy)]
pub(crate) struct Consent {
    pub purpose: &'static str,
    icon: Icon,
    asked: &'static str,
    asked_hint: &'static str,
    item: &'static str,
    given: &'static str,
    withdrawn: &'static str,
}

pub(crate) const MENTIONS_BY_MAIL: Consent = Consent {
    purpose: purpose::MENTIONS_BY_MAIL,
    icon: Icon::Bell,
    asked: "guest-mentions-by-mail",
    asked_hint: "guest-mentions-by-mail-hint",
    item: "guest-mentions-mail",
    given: "guest-mentions-on",
    withdrawn: "guest-mentions-off",
};

pub(crate) const INVITE_AGAIN: Consent = Consent {
    purpose: purpose::INVITE_AGAIN,
    icon: Icon::People,
    asked: "guest-invite-again",
    asked_hint: "guest-invite-again-hint",
    item: "guest-invite-again-item",
    given: "guest-invite-again-on",
    withdrawn: "guest-invite-again-off",
};

/// The consent asked on joining, ticked into the purposes given; unticked at first.
pub(crate) fn asked_on_joining(
    consent: Consent,
    given: RwSignal<BTreeSet<&'static str>>,
) -> impl IntoView {
    let hint = forms::hint_id();

    html::div().class("field").child((
        html::label().class("check").child((
            html::input()
                .r#type("checkbox")
                .attr("aria-describedby", hint.clone())
                .prop("checked", move || {
                    given.with(|given| given.contains(consent.purpose))
                })
                .on(ev::change, move |event| {
                    let ticked = event_target_checked(&event);
                    given.update(|given| {
                        if ticked {
                            given.insert(consent.purpose);
                        } else {
                            given.remove(consent.purpose);
                        }
                    });
                }),
            html::span().child(speech::said(consent.asked)),
        )),
        html::p()
            .class("hint")
            .id(hint)
            .child(speech::said(consent.asked_hint)),
    ))
}

/// The consent in the guest's menu, turned on or off at once and told so; a choice not kept shows the one before.
pub(crate) fn menu_item(consent: Consent, given: RwSignal<bool>, note: QuietNote) -> impl IntoView {
    html::button()
        .r#type("button")
        .attr("aria-pressed", move || given.get().to_string())
        .on(ev::click, move |_| {
            let wanted = !given.get_untracked();
            given.set(wanted);
            task::spawn_local(async move {
                match service::give_consent(consent.purpose, wanted).await {
                    Ok(()) => note.tell(speech::say(if wanted {
                        consent.given
                    } else {
                        consent.withdrawn
                    })),
                    Err(_) => {
                        _ = given.try_set(!wanted);
                        note.tell(speech::say("guest-consent-not-saved"));
                    }
                }
            });
        })
        .child((
            icons::mark(consent.icon),
            html::span().child(speech::said(consent.item)),
            html::span().class("switch").attr("aria-hidden", "true"),
        ))
}
