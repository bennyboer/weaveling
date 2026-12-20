use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::security::key_change::KeyDialog;
use crate::accounts::security::overview::Overview;
use crate::accounts::security::password_asking::Asked;
use crate::accounts::{HeldKey, SecondFactorInUse, authenticator};
use crate::shared::browser::moment;
use crate::shared::components::blocks;
use crate::shared::components::blocks::Row;
use crate::shared::components::disclosure;
use crate::shared::components::icons::{self, Icon};
use crate::speech;

const THE_APP: &str = "app";

/// The keys with the passkeys that sign in alone first.
pub(super) fn in_shown_order(mut keys: Vec<HeldKey>) -> Vec<HeldKey> {
    keys.sort_by_key(|key| !key.signs_in_alone);

    keys
}

/// The buttons that add a way to sign in.
/// Each is offered only when this Weaveling instance supports it.
pub(super) fn adding(overview: Overview, without_app: bool) -> impl IntoView {
    let session = overview.session;

    (
        (session.keys_offered() && authenticator::supported()).then(|| {
            (
                adding_button("security-add-passkey", "security-new-passkey", move || {
                    overview.add_key(true)
                }),
                adding_button("security-add-key", "security-new-key", move || {
                    overview.add_key(false)
                }),
            )
        }),
        (without_app && session.totp_offered()).then(|| {
            adding_button("security-set-up-app", "security-app", move || {
                overview.ask(Some(Asked::SettingUp))
            })
        }),
    )
}

/// A button that adds a way to sign in.
/// It shows a plus and the short name of the way, so that all of them fit in one row.
/// Screen readers and the tooltip still tell the whole action, like "Add a passkey".
fn adding_button(
    told: &'static str,
    shown: &'static str,
    pressed: impl Fn() + 'static,
) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("adding")
        .attr("aria-label", move || speech::say(told))
        .attr("title", move || speech::say(told))
        .on(ev::click, move |_| pressed())
        .child((
            icons::mark(Icon::Plus),
            html::span().child(speech::said(shown)),
        ))
}

/// A menu item: its message, whether it is dangerous, and what choosing it does.
type MenuItem = (&'static str, bool, Box<dyn Fn() + Send + Sync + 'static>);

/// The ⋮ menu of a sign-in way, with the actions for it.
/// Only one menu can be open on the page at a time.
fn way_menu(
    overview: Overview,
    named: String,
    labelled: String,
    items: Vec<MenuItem>,
) -> impl IntoView {
    let menu = overview.menu;
    let this = StoredValue::new(named);
    let open = Memo::new(move |_| {
        this.with_value(|this| menu.with(|shown| shown.as_deref() == Some(this.as_str())))
    });
    let items = StoredValue::new(items);
    let button: NodeRef<html::Button> = NodeRef::new();

    html::div()
        .class("way-actions")
        .on(ev::click, |event| event.stop_propagation())
        .on(
            ev::keydown,
            disclosure::closed_on_escape(
                move || open.get_untracked(),
                move || menu.set(None),
                button,
            ),
        )
        .child((
            html::button()
                .node_ref(button)
                .r#type("button")
                .class("menu-button")
                .attr("aria-label", labelled.clone())
                .attr("title", labelled)
                .attr("aria-expanded", move || open.get().to_string())
                .on(ev::click, move |_| {
                    this.with_value(|this| {
                        menu.update(|shown| {
                            *shown = (shown.as_deref() != Some(this.as_str())).then(|| this.clone())
                        })
                    })
                })
                .child(icons::mark(Icon::More)),
            move || open.get().then(|| menu_items(menu, items, button)),
        ))
}

fn menu_items(
    menu: RwSignal<Option<String>>,
    items: StoredValue<Vec<MenuItem>>,
    button: NodeRef<html::Button>,
) -> impl IntoView {
    html::div()
        .class("menu")
        .on(ev::click, move |_| disclosure::focus_given_back(button))
        .child(items.with_value(|listed| {
            listed
                .iter()
                .enumerate()
                .map(|(at, (label, danger, _))| {
                    html::button()
                        .r#type("button")
                        .class(("danger", *danger))
                        .on(ev::click, move |_| {
                            menu.set(None);
                            items.with_value(|listed| (listed[at].2)());
                        })
                        .child(speech::said(label))
                })
                .collect_view()
        }))
}

pub(super) fn key_row(key: HeldKey, overview: Overview) -> impl IntoView {
    let (named, marked, changing) = if key.signs_in_alone {
        (
            "security-passkey-named",
            "security-mark-alone",
            "key-demote",
        )
    } else {
        (
            "security-key-named",
            "security-mark-second-step",
            "key-promote",
        )
    };
    let title = speech::say_with(named, &[("name", key.name.as_str().into())]);
    let added = speech::say_with(
        "security-key-added",
        &[("when", moment::human_time(key.since).into())],
    );
    let labelled = speech::say_with(
        "security-key-actions",
        &[("name", key.name.as_str().into())],
    );
    let id = key.id.to_string();
    let held = StoredValue::new(key);
    let change = overview.change;
    let changed = move || {
        let key = held.get_value();
        match key.signs_in_alone {
            true => KeyDialog::Demoting(key),
            false => KeyDialog::Promoting(key),
        }
    };

    blocks::row(Row {
        leading: (),
        name: title,
        detail: added,
        marks: blocks::mark(speech::said(marked)),
        actions: way_menu(
            overview,
            id,
            labelled,
            vec![
                (
                    "key-rename",
                    false,
                    Box::new(move || change.open(KeyDialog::Renaming(held.get_value()))),
                ),
                (changing, false, Box::new(move || change.open(changed()))),
                (
                    "key-remove",
                    true,
                    Box::new(move || change.open(KeyDialog::Removing(held.get_value()))),
                ),
            ],
        ),
    })
}

pub(super) fn app_row(app: SecondFactorInUse, overview: Overview) -> impl IntoView {
    blocks::row(Row {
        leading: (),
        name: speech::said("security-app"),
        detail: speech::say_with(
            "security-app-on-since",
            &[("when", moment::human_time(app.since).into())],
        ),
        marks: blocks::mark(speech::said("security-mark-second-step")),
        actions: way_menu(
            overview,
            THE_APP.to_owned(),
            speech::say("security-app-actions"),
            vec![
                (
                    "two-step-set-up-anew",
                    false,
                    Box::new(move || overview.ask(Some(Asked::SettingUp))),
                ),
                (
                    "two-step-turn-off",
                    true,
                    Box::new(move || overview.ask(Some(Asked::TurningOff))),
                ),
            ],
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: &str, signs_in_alone: bool) -> HeldKey {
        HeldKey {
            id: crate::accounts::KeyId::from(id.to_owned()),
            name: id.to_owned(),
            since: time::macros::datetime!(2026-12-18 10:00 UTC),
            signs_in_alone,
        }
    }

    #[test]
    fn passkeys_that_sign_in_alone_are_listed_before_the_second_step_keys() {
        // given: a second-step key between two passkeys
        let keys = vec![key("first", true), key("second", false), key("third", true)];

        // when: they are put in the order shown
        let shown = in_shown_order(keys);

        // then: the passkeys come first, each kind in the order held
        let ids: Vec<&str> = shown.iter().map(|key| key.id.as_str()).collect();
        assert_eq!(ids, ["first", "third", "second"]);
    }
}
