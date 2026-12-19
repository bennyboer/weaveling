use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use leptos_router::hooks;

use crate::accounts::key_dialogs::KeyChangeAsked;
use crate::accounts::security::Step;
use crate::accounts::security::key_change::{HeldKeys, KeyChange, KeyDialog};
use crate::accounts::security::password_asking::{
    ADDING_KEY, ADDING_PASSKEY, Asked, DRAWING, PasswordAsking, SETTING_UP, TURNING_OFF,
};
use crate::accounts::security::{second_step, ways};
use crate::accounts::{
    CurrentSession, SecondFactorInUse, SignInState, authenticator, key_dialogs, service,
};
use crate::instance::setup;
use crate::shared::browser::route;
use crate::shared::components::blocks;
use crate::shared::components::blocks::ListCard;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Greets someone who has just signed up.
/// It offers to set up a passkey or a second step now, or to leave it for later.
fn welcome(welcomed: bool) -> impl IntoView {
    welcomed.then(|| {
        html::section().class("welcome").role("status").child((
            html::p().child(speech::said("security-welcome")),
            html::a()
                .href(route::WORKSPACE)
                .child(speech::said("security-welcome-later")),
        ))
    })
}

/// The Security page as it first shows: the second step, the recovery codes, and the ways to sign in,
/// with what was said or failed last, the password asked for a change, and the key dialogs.
#[derive(Clone, Copy)]
pub(super) struct Overview {
    pub(super) session: CurrentSession,
    step: RwSignal<Step>,
    turned_off: RwSignal<bool>,
    pub(super) refused: Refused,
    pub(super) asking: RwSignal<Option<Asked>>,
    /// The way whose menu is open; only one is open at a time.
    pub(super) menu: RwSignal<Option<String>>,
    keys: HeldKeys,
    pub(super) change: KeyChange,
    said: RwSignal<Option<&'static str>>,
    welcomed: bool,
    naming: Act<String>,
    renaming: Act<String>,
    removing: Act<String>,
    promoting: Act<String>,
    demoting: Act<String>,
}

impl Overview {
    pub(super) fn of(
        session: CurrentSession,
        step: RwSignal<Step>,
        turned_off: RwSignal<bool>,
    ) -> Self {
        let refused = Refused::new();
        let keys = HeldKeys::asked(refused);
        let said = RwSignal::new(None);
        let change = KeyChange::of(keys, session, step, said);
        let overview = Self {
            session,
            step,
            turned_off,
            refused,
            asking: RwSignal::new(None),
            menu: RwSignal::new(None),
            keys,
            change,
            said,
            welcomed: hooks::use_query_map()
                .read_untracked()
                .get("welcome")
                .is_some(),
            naming: Act::new(move |name: String, _: Here| change.name_the_new_key(name)),
            renaming: Act::new(move |name: String, _: Here| change.rename(name)),
            removing: Act::new(move |password: String, _: Here| change.remove(password)),
            promoting: Act::new(move |password: String, _: Here| change.promote(password)),
            demoting: Act::new(move |password: String, _: Here| change.demote(password)),
        };
        overview.close_the_menu_when_away();

        overview
    }

    fn close_the_menu_when_away(self) {
        let menu = self.menu;
        let clicking_away = window_event_listener(ev::click, move |_| menu.set(None));
        let escaping = window_event_listener(ev::keydown, move |event| {
            if event.key() == "Escape" {
                menu.set(None);
            }
        });
        on_cleanup(move || {
            clicking_away.remove();
            escaping.remove();
        });
    }

    /// Asks for the password before a change, or stops asking.
    pub(super) fn ask(self, asked: Option<Asked>) {
        self.asking.set(asked);
    }

    /// Begins adding a key, what was said before forgotten.
    pub(super) fn add_key(self, passkey: bool) {
        self.said.set(None);
        self.ask(Some(Asked::AddingKey { passkey }));
    }

    pub(super) fn view(self) -> impl IntoView {
        move || match self.session.state() {
            SignInState::SignedIn(account) => self.signed_in(account.second_factor).into_any(),
            _ => setup::without_accounts().into_any(),
        }
    }

    fn signed_in(self, factor: Option<SecondFactorInUse>) -> impl IntoView {
        (
            move || {
                self.turned_off.get().then(|| {
                    html::p()
                        .class("notice")
                        .role("status")
                        .child(speech::said("two-step-turned-off"))
                })
            },
            welcome(self.welcomed),
            move || {
                self.said.get().map(|message| {
                    html::p()
                        .class("notice")
                        .role("status")
                        .child(speech::said(message))
                })
            },
            self.refused.shown(),
            blocks::cards((
                second_step::second_step_card(self, factor),
                factor.map(|factor| second_step::codes_card(self, factor)),
            )),
            self.ways(factor.filter(|factor| factor.answered_by_totp)),
            self.key_dialog(),
        )
    }

    /// The card that lists the ways to sign in, with the buttons that add one.
    fn ways(self, app: Option<SecondFactorInUse>) -> impl IntoView {
        blocks::list_card(ListCard {
            style_class: "ways",
            heading: speech::said("security-ways"),
            tools: ways::adding(self, app.is_none()),
            body: (
                move || self.password_asked(),
                move || {
                    (self.keys.listed.with(Vec::is_empty) && app.is_none()).then(|| {
                        html::p()
                            .class("hint")
                            .child(speech::said("security-ways-none"))
                    })
                },
                blocks::rows((
                    move || {
                        crate::accounts::security::ways::in_shown_order(self.keys.listed.get())
                            .into_iter()
                            .map(|key| ways::key_row(key, self))
                            .collect_view()
                    },
                    app.map(|app| ways::app_row(app, self)),
                )),
            ),
            foot: (!self.session.keys_offered() && !self.session.totp_offered()).then(|| {
                html::p()
                    .class("hint unavailable")
                    .child(speech::said("two-step-unavailable"))
            }),
        })
    }

    /// The password asked for a change of the ways, while one is begun.
    fn password_asked(self) -> Option<AnyView> {
        match self.asking.get() {
            Some(Asked::TurningOff) => Some(self.turning_off().into_any()),
            Some(Asked::SettingUp) => Some(self.setting_up().into_any()),
            Some(Asked::AddingKey { passkey }) => Some(self.adding_key(passkey).into_any()),
            Some(Asked::Drawing) | None => None,
        }
    }

    fn key_dialog(self) -> impl IntoView {
        let close = move || self.change.close();
        let in_dialog = self.change.refused;

        move || {
            self.change.shown.get().map(|shown| match shown {
                KeyDialog::Naming(_) => {
                    key_dialogs::naming_the_new_key(self.naming, in_dialog, close).into_any()
                }
                KeyDialog::Renaming(key) => {
                    key_dialogs::renaming(key.name, self.renaming, in_dialog, close).into_any()
                }
                KeyDialog::Removing(key) => key_dialogs::asking_the_password(KeyChangeAsked {
                    words: &key_dialogs::REMOVING,
                    named: &key.name,
                    done: self.removing,
                    refused: in_dialog,
                    close,
                })
                .into_any(),
                KeyDialog::Promoting(key) => key_dialogs::asking_the_password(KeyChangeAsked {
                    words: &key_dialogs::PROMOTING,
                    named: &key.name,
                    done: self.promoting,
                    refused: in_dialog,
                    close,
                })
                .into_any(),
                KeyDialog::Demoting(key) => key_dialogs::asking_the_password(KeyChangeAsked {
                    words: &key_dialogs::DEMOTING,
                    named: &key.name,
                    done: self.demoting,
                    refused: in_dialog,
                    close,
                })
                .into_any(),
            })
        }
    }

    fn setting_up(self) -> impl IntoView {
        PasswordAsking::for_change(&SETTING_UP, self.asking, move |password| async move {
            let setting_up = service::begin_setting_up_totp(&password).await?;
            self.ask(None);
            self.step.set(Step::SettingUp(setting_up));

            Ok(())
        })
        .view()
    }

    fn adding_key(self, passkey: bool) -> impl IntoView {
        let words = if passkey {
            &ADDING_PASSKEY
        } else {
            &ADDING_KEY
        };

        PasswordAsking::for_change(words, self.asking, move |password| async move {
            let asked = service::begin_adding_key(passkey, None, &password).await?;
            self.ask(None);
            match authenticator::made(&asked).await {
                Ok(answer) => self.change.open(KeyDialog::Naming(answer)),
                Err(not_made) => {
                    self.said
                        .set(Some(crate::accounts::security::key_change::not_made_said(
                            not_made,
                        )))
                }
            }

            Ok(())
        })
        .view()
    }

    pub(super) fn drawing(self) -> impl IntoView {
        PasswordAsking::for_change(&DRAWING, self.asking, move |password| async move {
            let codes = service::draw_recovery_codes(&password).await?;
            self.session.look_again();
            self.step.set(Step::Keeping {
                codes,
                notice: "two-step-codes-drawn",
            });

            Ok(())
        })
        .view()
    }

    fn turning_off(self) -> impl IntoView {
        PasswordAsking::for_change(&TURNING_OFF, self.asking, move |password| async move {
            service::turn_off_totp(&password).await?;
            self.ask(None);
            self.turned_off.set(true);
            self.session.look_again();

            Ok(())
        })
        .view()
    }
}
