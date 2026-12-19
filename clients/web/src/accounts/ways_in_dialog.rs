use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::accounts::model::{AccountId, ListedAccount};
use crate::accounts::roster::{Intent, Roster};
use crate::accounts::{HeldKey, WaysIn, service};
use crate::shared::browser::moment;
use crate::shared::components::dialog;
use crate::speech;

/// The sign-in way the operator is about to remove from the account.
/// The operator is asked to confirm before it is removed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Removing {
    Key(HeldKey),
    Totp,
}

/// Shows the ways an account can sign in.
///
/// Every way except the password can be removed, for an account holder who lost it.
/// Each removal must be confirmed, and the dialog says what happens after it.
#[derive(Clone, Copy)]
pub(super) struct WaysInDialog {
    id: StoredValue<AccountId>,
    name: StoredValue<String>,
    roster: Roster,
    ways: RwSignal<Option<WaysIn>>,
    asking: RwSignal<Option<Removing>>,
}

impl WaysInDialog {
    pub(super) fn of(account: ListedAccount, roster: Roster) -> Self {
        let dialog = Self {
            id: StoredValue::new(account.id),
            name: StoredValue::new(account.name),
            roster,
            ways: RwSignal::new(None),
            asking: RwSignal::new(None),
        };
        dialog.look();

        dialog
    }

    /// Asks for the ways the account signs in anew.
    fn look(self) {
        task::spawn_local(async move {
            match service::ways_in(&self.id.get_value()).await {
                Ok(seen) => _ = self.ways.try_set(Some(seen)),
                Err(failed) => self.roster.refuse(failed),
            }
        });
    }

    /// Asks to be sure before the way is removed, what failed before forgotten.
    fn ask(self, removing: Removing) {
        self.roster.forget_refused();
        self.asking.set(Some(removing));
    }

    /// Keeps the way after all.
    fn keep(self) {
        self.roster.forget_refused();
        self.asking.set(None);
    }

    fn remove(self, removing: Removing) {
        let intent = match removing {
            Removing::Key(key) => Intent::RemoveKey(key.id),
            Removing::Totp => Intent::TurnOffSecondFactor,
        };
        let landing = self.roster.intended(&self.id.get_value(), intent);
        task::spawn_local(async move {
            if landing.await {
                _ = self.asking.try_set(None);
                self.look();
            }
        });
    }

    fn changing(self) -> bool {
        self.id.with_value(|id| self.roster.changing(id))
    }

    pub(super) fn view(self) -> impl IntoView {
        let title = Signal::derive(move || {
            speech::say_with(
                "instance-ways-dialog",
                &[("name", self.name.get_value().into())],
            )
        });

        dialog::modal(
            title,
            "ways-in",
            move || self.roster.close(self.roster.seeing_ways_in),
            (
                move || {
                    self.ways
                        .get()
                        .map(|seen| html::ul().class("ways").child(rows(&seen, self)))
                },
                move || {
                    let seen = self.ways.get()?;
                    let removing = self.asking.get()?;

                    Some(self.sure(&seen, removing))
                },
                move || {
                    self.asking
                        .with(Option::is_none)
                        .then(|| self.roster.refused.shown())
                },
                html::div().class("dialog-actions").child(
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| {
                            self.roster.close(self.roster.seeing_ways_in)
                        })
                        .child(speech::said("instance-ways-close")),
                ),
            ),
        )
    }

    /// Asks to be sure before a way is removed, saying what the account is left with.
    fn sure(self, seen: &WaysIn, removing: Removing) -> impl IntoView + use<> {
        let (heading, confirm) = match &removing {
            Removing::Key(key) => (
                speech::say_with(
                    "instance-ways-removing",
                    &[("name", key.name.as_str().into())],
                ),
                if key.signs_in_alone {
                    "instance-ways-remove-passkey"
                } else {
                    "instance-ways-remove-key"
                },
            ),
            Removing::Totp => (
                speech::say("instance-ways-turning-off"),
                "instance-ways-turn-off-app",
            ),
        };
        let follows = speech::say_with(
            what_follows(seen, &removing),
            &[("name", self.name.get_value().into())],
        );
        let removing = StoredValue::new(removing);

        html::section()
            .class("sure")
            .role("alertdialog")
            .attr("aria-label", heading.clone())
            .child((
                html::h3().child(heading),
                html::p().child(follows),
                html::p()
                    .class("hint")
                    .child(speech::said("instance-ways-make-sure")),
                self.roster.refused.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| self.keep())
                        .child(speech::said("instance-ways-keep")),
                    html::button()
                        .r#type("button")
                        .class("danger")
                        .attr("aria-busy", move || self.changing().then_some("true"))
                        .on(ev::click, move |_| self.remove(removing.get_value()))
                        .child(speech::said(confirm)),
                )),
            ))
    }
}

/// A way the account signs in, as the dialog lists it: what it is, since when or how many are left,
/// its tag, and what removes it.
struct Way {
    what: String,
    meta: String,
    tag: Option<&'static str>,
    act: Option<(&'static str, String, Removing)>,
}

fn row(way: Way, dialog: WaysInDialog) -> impl IntoView {
    html::li().class("way").child((
        html::div().class("what").child((
            html::p().class("name").child(way.what),
            html::p().class("meta").child(way.meta),
        )),
        way.tag
            .map(|tag| html::span().class("tag").child(speech::said(tag))),
        way.act.map(|(label, about, removing)| {
            let removing = StoredValue::new(removing);

            html::button()
                .r#type("button")
                .attr("aria-label", about)
                .disabled(move || dialog.changing())
                .on(ev::click, move |_| dialog.ask(removing.get_value()))
                .child(speech::said(label))
        }),
    ))
}

fn key_way(key: &HeldKey) -> Way {
    let named = speech::say_with(
        if key.signs_in_alone {
            "security-passkey-named"
        } else {
            "security-key-named"
        },
        &[("name", key.name.as_str().into())],
    );

    Way {
        what: named.clone(),
        meta: speech::say_with(
            "security-key-added",
            &[("when", moment::human_time(key.since).into())],
        ),
        tag: Some(if key.signs_in_alone {
            "instance-ways-signs-in-alone"
        } else {
            "instance-ways-second-step"
        }),
        act: Some((
            "instance-ways-remove",
            speech::say_with(
                "instance-ways-remove-named",
                &[("name", named.as_str().into())],
            ),
            Removing::Key(key.clone()),
        )),
    }
}

fn rows(seen: &WaysIn, dialog: WaysInDialog) -> impl IntoView + use<> {
    let password = row(
        Way {
            what: speech::say("instance-ways-password"),
            meta: speech::say("instance-ways-password-hint"),
            tag: Some("instance-ways-always-kept"),
            act: None,
        },
        dialog,
    );
    let keys = seen
        .keys
        .iter()
        .map(|key| row(key_way(key), dialog))
        .collect_view();
    let app = seen.totp_since.map(|since| {
        row(
            Way {
                what: speech::say("security-app"),
                meta: speech::say_with(
                    "security-app-on-since",
                    &[("when", moment::human_time(since).into())],
                ),
                tag: Some("instance-ways-second-step"),
                act: Some((
                    "instance-ways-turn-off",
                    speech::say("instance-ways-turn-off-app"),
                    Removing::Totp,
                )),
            },
            dialog,
        )
    });
    let codes = seen.recovery_codes_left.map(|left| {
        row(
            Way {
                what: speech::say("security-codes"),
                meta: speech::say_with("security-codes-left", &[("left", left.to_string().into())]),
                tag: None,
                act: None,
            },
            dialog,
        )
    });

    (password, keys, app, codes)
}

/// Returns the message that says what the account is left with after the way is removed.
/// Removing a passkey does not remove a second step.
/// Removing the last second step leaves only the password.
fn what_follows(seen: &WaysIn, removing: &Removing) -> &'static str {
    let second_steps_left = seen
        .keys
        .iter()
        .filter(|key| !key.signs_in_alone && *removing != Removing::Key((*key).clone()))
        .count()
        + usize::from(seen.totp_since.is_some() && *removing != Removing::Totp);

    if let Removing::Key(key) = removing
        && key.signs_in_alone
        && seen.recovery_codes_left.is_none()
    {
        return "instance-ways-still-password";
    }
    if second_steps_left > 0 {
        return "instance-ways-still-second-step";
    }

    "instance-ways-password-alone"
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;

    fn key(id: &str, signs_in_alone: bool) -> HeldKey {
        HeldKey {
            id: crate::accounts::KeyId::from(id.to_owned()),
            name: id.to_owned(),
            since: OffsetDateTime::UNIX_EPOCH,
            signs_in_alone,
        }
    }

    fn holding(keys: Vec<HeldKey>, app: bool) -> WaysIn {
        let second_step = app || keys.iter().any(|key| !key.signs_in_alone);

        WaysIn {
            keys,
            totp_since: app.then_some(OffsetDateTime::UNIX_EPOCH),
            recovery_codes_left: second_step.then_some(10),
        }
    }

    #[test]
    fn a_passkey_removed_leaves_the_password_and_whatever_second_step_there_is() {
        // expect: with no second step, the password alone is left, as it was
        assert_eq!(
            what_follows(
                &holding(vec![key("mac", true)], false),
                &Removing::Key(key("mac", true))
            ),
            "instance-ways-still-password"
        );
        // and: beside a second step, that step stays
        assert_eq!(
            what_follows(
                &holding(vec![key("mac", true)], true),
                &Removing::Key(key("mac", true))
            ),
            "instance-ways-still-second-step"
        );
    }

    #[test]
    fn the_last_second_step_removed_leaves_the_password_alone_and_any_other_keeps_the_step() {
        // expect: the only key answering the step leaves the password alone
        assert_eq!(
            what_follows(
                &holding(vec![key("blue", false), key("mac", true)], false),
                &Removing::Key(key("blue", false))
            ),
            "instance-ways-password-alone"
        );
        // and: so does the app where no key answers
        assert_eq!(
            what_follows(&holding(vec![key("mac", true)], true), &Removing::Totp),
            "instance-ways-password-alone"
        );
        // and: a key beside the app, or the app beside a key, keeps the step
        assert_eq!(
            what_follows(
                &holding(vec![key("blue", false)], true),
                &Removing::Key(key("blue", false))
            ),
            "instance-ways-still-second-step"
        );
        assert_eq!(
            what_follows(&holding(vec![key("blue", false)], true), &Removing::Totp),
            "instance-ways-still-second-step"
        );
        // and: so does another key
        assert_eq!(
            what_follows(
                &holding(vec![key("blue", false), key("green", false)], false),
                &Removing::Key(key("blue", false))
            ),
            "instance-ways-still-second-step"
        );
    }
}
