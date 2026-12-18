use std::future::Future;

use accounts_contract::SettingUpTotpDTO;
use leptos::prelude::*;
use leptos::{IntoView, component, ev, html, task, view};
use leptos_router::hooks;
use qrcodegen::{QrCode, QrCodeEcc};
use serde_json::Value;

use crate::accounts::authenticator::{self, NoKey};
use crate::accounts::sign_in::{code_boxes, is_whole};
use crate::accounts::{
    CurrentSession, HeldKey, PreferredWay, SecondFactorInUse, SecondStepWay, SignInState,
    key_dialogs, service,
};
use crate::act::{Act, Here};
use crate::blocks;
use crate::copy_button::copy_button;
use crate::http::ApiError;
use crate::icons::{self, Icon};
use crate::moment;
use crate::problem::Refused;
use crate::route;
use crate::setup;
use crate::shell;
use crate::speech;

const QUIET_ZONE: i32 = 2;

/// How many recovery codes are drawn at once.
const RECOVERY_CODES: u64 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Overview,
    SettingUp(SettingUpTotpDTO),
    Keeping {
        codes: Vec<String>,
        notice: &'static str,
    },
}

#[component]
pub fn SecurityPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let step = RwSignal::new(Step::Overview);
    let turned_off = RwSignal::new(false);

    (shell::masthead(None), move || match step.get() {
        Step::Overview => blocks::page(
            "security",
            speech::said("security-heading"),
            Some("security-hint"),
            (),
            Overview::of(session, step, turned_off).view(),
        )
        .into_any(),
        Step::SettingUp(setting_up) => html::main()
            .class("operating security")
            .child(SettingUpApp::with(session, setting_up, step).view())
            .into_any(),
        Step::Keeping { codes, notice } => html::main()
            .class("operating security")
            .child(keeping(codes, notice, step))
            .into_any(),
    })
}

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

/// What a key dialog is about.
/// It is either naming the key the browser just made, or changing a key the account already has.
#[derive(Debug, Clone, PartialEq)]
enum KeyDialog {
    Naming(Value),
    Renaming(HeldKey),
    Removing(HeldKey),
    Promoting(HeldKey),
    Demoting(HeldKey),
}

impl KeyDialog {
    fn into_held(self) -> Option<HeldKey> {
        match self {
            Self::Naming(_) => None,
            Self::Renaming(key)
            | Self::Removing(key)
            | Self::Promoting(key)
            | Self::Demoting(key) => Some(key),
        }
    }
}

const THE_APP: &str = "app";

/// The keys of the account as the page lists them, and what failed when they were asked for.
#[derive(Clone, Copy)]
struct HeldKeys {
    listed: RwSignal<Vec<HeldKey>>,
    refused: Refused,
}

impl HeldKeys {
    fn asked(refused: Refused) -> Self {
        let keys = Self {
            listed: RwSignal::new(Vec::new()),
            refused,
        };
        keys.look();

        keys
    }

    /// Asks for the keys anew.
    fn look(self) {
        task::spawn_local(async move {
            match service::keys().await {
                Ok(held) => self.listed.set(held),
                Err(failed) => self.refused.tell(failed),
            }
        });
    }
}

/// A key being named or changed in a dialog, and what the page does once it is.
#[derive(Clone, Copy)]
struct KeyChange {
    shown: RwSignal<Option<KeyDialog>>,
    refused: Refused,
    keys: HeldKeys,
    session: CurrentSession,
    step: RwSignal<Step>,
    said: RwSignal<Option<&'static str>>,
}

impl KeyChange {
    fn open(self, dialog: KeyDialog) {
        self.shown.set(Some(dialog));
    }

    fn close(self) {
        self.refused.clear();
        self.shown.set(None);
    }

    /// The id of the key in the dialog shown, if it is the dialog `wanted`.
    fn key_in(self, wanted: fn(&KeyDialog) -> bool) -> Option<String> {
        self.shown
            .get_untracked()
            .filter(wanted)
            .and_then(KeyDialog::into_held)
            .map(|key| key.id)
    }

    /// The dialog closes, and the session and the keys are asked for anew.
    fn changed(self) {
        self.shown.set(None);
        self.session.look_again();
        self.keys.look();
    }

    /// Shows the recovery codes a change gave, or says it was done.
    fn codes_or_said(self, codes: Option<Vec<String>>, notice: &'static str, said: &'static str) {
        match codes {
            Some(codes) => self.step.set(Step::Keeping { codes, notice }),
            None => self.said.set(Some(said)),
        }
    }

    fn name_the_new_key(self, name: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let answer = match self.shown.get_untracked() {
            Some(KeyDialog::Naming(answer)) => Some(answer),
            _ => None,
        };

        async move {
            let Some(answer) = answer else { return };
            match service::finish_adding_key(&name, answer).await {
                Ok(codes) => {
                    self.changed();
                    self.codes_or_said(codes, "key-added-with-codes", "key-added");
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }

    fn rename(self, name: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let renamed = self.key_in(|shown| matches!(shown, KeyDialog::Renaming(_)));

        async move {
            let Some(id) = renamed else { return };
            match service::rename_key(&id, &name).await {
                Ok(()) => {
                    self.shown.set(None);
                    self.keys.look();
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }

    fn remove(self, password: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let removed = self.key_in(|shown| matches!(shown, KeyDialog::Removing(_)));

        async move {
            let Some(id) = removed else { return };
            match service::remove_key(&id, &password).await {
                Ok(()) => {
                    self.said.set(Some("key-removed"));
                    self.changed();
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }

    fn promote(self, password: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let promoted = self.key_in(|shown| matches!(shown, KeyDialog::Promoting(_)));

        async move {
            let Some(id) = promoted else { return };
            let asked = match service::begin_adding_key(true, Some(&id), &password).await {
                Ok(asked) => asked,
                Err(failed) => return self.refused.tell(failed),
            };
            let answer = match authenticator::made(&asked).await {
                Ok(answer) => answer,
                Err(not_made) => {
                    self.shown.set(None);
                    return self
                        .said
                        .set(Some(crate::accounts::security::not_made_said(not_made)));
                }
            };
            match service::promote_key(&id, answer, &password).await {
                Ok(()) => {
                    self.said.set(Some("key-promoted"));
                    self.changed();
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }

    fn demote(self, password: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let demoted = self.key_in(|shown| matches!(shown, KeyDialog::Demoting(_)));

        async move {
            let Some(id) = demoted else { return };
            match service::demote_key(&id, &password).await {
                Ok(codes) => {
                    self.changed();
                    self.codes_or_said(codes, "key-demoted-with-codes", "key-demoted");
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }
}

/// What is said when the browser made no key.
fn not_made_said(not_made: NoKey) -> &'static str {
    match not_made {
        NoKey::Cancelled => "key-not-made",
        NoKey::HeldAlready => "key-held-here",
        NoKey::Failed => "key-failed",
    }
}

/// The keys with the passkeys that sign in alone first.
fn in_shown_order(mut keys: Vec<HeldKey>) -> Vec<HeldKey> {
    keys.sort_by_key(|key| !key.signs_in_alone);

    keys
}

/// The Security page as it first shows: the second step, the recovery codes, and the ways to sign in,
/// with what was said or failed last, the password asked for a change, and the key dialogs.
#[derive(Clone, Copy)]
struct Overview {
    session: CurrentSession,
    step: RwSignal<Step>,
    turned_off: RwSignal<bool>,
    refused: Refused,
    asking: RwSignal<Option<Asked>>,
    /// The way whose menu is open; only one is open at a time.
    menu: RwSignal<Option<String>>,
    keys: HeldKeys,
    change: KeyChange,
    said: RwSignal<Option<&'static str>>,
    welcomed: bool,
    naming: Act<String>,
    renaming: Act<String>,
    removing: Act<String>,
    promoting: Act<String>,
    demoting: Act<String>,
}

impl Overview {
    fn of(session: CurrentSession, step: RwSignal<Step>, turned_off: RwSignal<bool>) -> Self {
        let refused = Refused::new();
        let keys = HeldKeys::asked(refused);
        let said = RwSignal::new(None);
        let change = KeyChange {
            shown: RwSignal::new(None),
            refused: Refused::new(),
            keys,
            session,
            step,
            said,
        };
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
    fn ask(self, asked: Option<Asked>) {
        self.asking.set(asked);
    }

    /// Begins adding a key, what was said before forgotten.
    fn add_key(self, passkey: bool) {
        self.said.set(None);
        self.ask(Some(Asked::AddingKey { passkey }));
    }

    fn view(self) -> impl IntoView {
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
                second_step_card(self, factor),
                factor.map(|factor| codes_card(self, factor)),
            )),
            self.ways(factor.filter(|factor| factor.answered_by_totp)),
            self.key_dialog(),
        )
    }

    /// The card that lists the ways to sign in, with the buttons that add one.
    fn ways(self, app: Option<SecondFactorInUse>) -> impl IntoView {
        blocks::list_card(
            "ways",
            speech::said("security-ways"),
            adding(self, app.is_none()),
            (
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
                        crate::accounts::security::in_shown_order(self.keys.listed.get())
                            .into_iter()
                            .map(|key| key_row(key, self))
                            .collect_view()
                    },
                    app.map(|app| app_row(app, self)),
                )),
            ),
            (!self.session.keys_offered() && !self.session.totp_offered()).then(|| {
                html::p()
                    .class("hint unavailable")
                    .child(speech::said("two-step-unavailable"))
            }),
        )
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
                KeyDialog::Removing(key) => key_dialogs::asking_the_password(
                    &key_dialogs::REMOVING,
                    &key.name,
                    self.removing,
                    in_dialog,
                    close,
                )
                .into_any(),
                KeyDialog::Promoting(key) => key_dialogs::asking_the_password(
                    &key_dialogs::PROMOTING,
                    &key.name,
                    self.promoting,
                    in_dialog,
                    close,
                )
                .into_any(),
                KeyDialog::Demoting(key) => key_dialogs::asking_the_password(
                    &key_dialogs::DEMOTING,
                    &key.name,
                    self.demoting,
                    in_dialog,
                    close,
                )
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
                Err(not_made) => self
                    .said
                    .set(Some(crate::accounts::security::not_made_said(not_made))),
            }

            Ok(())
        })
        .view()
    }

    fn drawing(self) -> impl IntoView {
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

/// The card that says whether a second step is asked after the password.
/// When more than one way answers it, the card also lets the account choose which is asked first.
fn second_step_card(overview: Overview, factor: Option<SecondFactorInUse>) -> impl IntoView {
    blocks::card(
        "second-step",
        (
            html::h2().child(speech::said("security-second-step")),
            html::p().class("status").child(match factor {
                Some(factor) => speech::say_about(
                    "security-second-step-on",
                    "when",
                    &moment::human_time(factor.since),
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
fn codes_card(overview: Overview, factor: SecondFactorInUse) -> impl IntoView {
    let left = factor.recovery_codes_left;

    blocks::card(
        "codes",
        (
            html::h2().child(speech::said("security-codes")),
            blocks::usage(
                speech::say_about("security-codes-left", "left", &left.to_string()),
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

/// The buttons that add a way to sign in.
/// Each is offered only when this Weaveling instance supports it.
fn adding(overview: Overview, without_app: bool) -> impl IntoView {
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

    html::div()
        .class("way-actions")
        .on(ev::click, |event| event.stop_propagation())
        .child((
            html::button()
                .r#type("button")
                .class("menu-button")
                .attr("aria-label", labelled.clone())
                .attr("title", labelled)
                .attr("aria-haspopup", "menu")
                .attr("aria-expanded", move || open.get().to_string())
                .on(ev::click, move |_| {
                    this.with_value(|this| {
                        menu.update(|shown| {
                            *shown = (shown.as_deref() != Some(this.as_str())).then(|| this.clone())
                        })
                    })
                })
                .child(icons::mark(Icon::More)),
            move || open.get().then(|| menu_items(menu, items)),
        ))
}

fn menu_items(menu: RwSignal<Option<String>>, items: StoredValue<Vec<MenuItem>>) -> impl IntoView {
    html::div()
        .class("menu")
        .role("menu")
        .child(items.with_value(|listed| {
            listed
                .iter()
                .enumerate()
                .map(|(at, (label, danger, _))| {
                    html::button()
                        .r#type("button")
                        .role("menuitem")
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

fn key_row(key: HeldKey, overview: Overview) -> impl IntoView {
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
    let title = speech::say_about(named, "name", &key.name);
    let added = speech::say_about("security-key-added", "when", &moment::human_time(key.since));
    let labelled = speech::say_about("security-key-actions", "name", &key.name);
    let id = key.id.clone();
    let held = StoredValue::new(key);
    let change = overview.change;
    let changed = move || {
        let key = held.get_value();
        match key.signs_in_alone {
            true => KeyDialog::Demoting(key),
            false => KeyDialog::Promoting(key),
        }
    };

    blocks::row(
        (),
        title,
        added,
        blocks::mark(speech::said(marked)),
        way_menu(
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
    )
}

fn app_row(app: SecondFactorInUse, overview: Overview) -> impl IntoView {
    blocks::row(
        (),
        speech::said("security-app"),
        speech::say_about(
            "security-app-on-since",
            "when",
            &moment::human_time(app.since),
        ),
        blocks::mark(speech::said("security-mark-second-step")),
        way_menu(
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
    )
}

/// Setting up an authenticator app: the code to scan or type, and the form that confirms it with a code
/// the app shows; a whole code is confirmed at once.
#[derive(Clone, Copy)]
struct SettingUpApp {
    setting_up: StoredValue<SettingUpTotpDTO>,
    step: RwSignal<Step>,
    code: RwSignal<String>,
    refused: Refused,
    finishing: Act,
}

impl SettingUpApp {
    fn with(session: CurrentSession, setting_up: SettingUpTotpDTO, step: RwSignal<Step>) -> Self {
        let code = RwSignal::new(String::new());
        let refused = Refused::new();
        let finishing = Act::new(move |(), _: Here| {
            refused.clear();
            let typed = code.get_untracked();

            async move {
                match service::finish_setting_up_totp(&typed).await {
                    Ok(codes) => {
                        session.look_again();
                        step.set(Step::Keeping {
                            codes,
                            notice: "two-step-on-now",
                        });
                    }
                    Err(failed) => {
                        code.set(String::new());
                        refused.tell(failed);
                    }
                }
            }
        });
        Effect::new(move |_| {
            if is_whole(&code.get()) {
                finishing.start(());
            }
        });

        Self {
            setting_up: StoredValue::new(setting_up),
            step,
            code,
            refused,
            finishing,
        }
    }

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("two-step-set-up-heading")),
            html::p()
                .class("hint")
                .child(speech::said("two-step-set-up-hint")),
            html::div()
                .class("steps")
                .child((self.scanning(), self.confirming())),
        )
    }

    fn scanning(self) -> impl IntoView {
        let (uri, secret) = self
            .setting_up
            .with_value(|setting_up| (setting_up.otpauth_uri.clone(), setting_up.secret.clone()));

        html::section().class("scanning").child((
            html::h2().child(speech::said("two-step-scan")),
            html::div().class("scan").child((
                qr_code(&uri),
                html::div().class("typing").child((
                    html::p()
                        .class("hint")
                        .child(speech::said("two-step-cannot-scan")),
                    html::code().class("key").child(grouped(&secret)),
                    copy_button("two-step-copy-key", secret),
                )),
            )),
        ))
    }

    fn confirming(self) -> impl IntoView {
        html::section().class("confirming").child((
            html::h2().child(speech::said("two-step-code")),
            html::form()
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    self.finishing.start(());
                })
                .child((
                    code_boxes(speech::said("code-field"), self.code),
                    self.refused.shown(),
                    html::div().class("buttons").child((
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| self.step.set(Step::Overview))
                            .child(speech::said("two-step-cancel")),
                        html::button()
                            .r#type("submit")
                            .class("primary")
                            .attr("aria-busy", move || self.finishing.busy())
                            .child(speech::said("two-step-confirm")),
                    )),
                    html::p()
                        .class("hint")
                        .child(speech::said("two-step-nothing-yet")),
                )),
        ))
    }
}

/// A change that asks for the password first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Drawing,
    TurningOff,
    SettingUp,
    AddingKey { passkey: bool },
}

/// The texts of a change that needs the password first.
/// They are a hint that says what the change does, and the label of the button that makes it.
struct PasswordAsked {
    hint: &'static str,
    confirming: &'static str,
    danger: bool,
}

const DRAWING: PasswordAsked = PasswordAsked {
    hint: "two-step-draw-codes-hint",
    confirming: "two-step-draw-codes",
    danger: false,
};

const TURNING_OFF: PasswordAsked = PasswordAsked {
    hint: "two-step-turn-off-hint",
    confirming: "two-step-turn-off",
    danger: true,
};

const SETTING_UP: PasswordAsked = PasswordAsked {
    hint: "two-step-set-up-password-hint",
    confirming: "security-password-go-on",
    danger: false,
};

const ADDING_PASSKEY: PasswordAsked = PasswordAsked {
    hint: "security-add-passkey-hint",
    confirming: "security-password-go-on",
    danger: false,
};

const ADDING_KEY: PasswordAsked = PasswordAsked {
    hint: "security-add-key-hint",
    confirming: "security-password-go-on",
    danger: false,
};

/// The password asked right in the page before a change, with what the change does and what failed.
#[derive(Clone, Copy)]
struct PasswordAsking {
    words: &'static PasswordAsked,
    asking: RwSignal<Option<Asked>>,
    password: RwSignal<String>,
    refused: Refused,
    answering: Act,
}

impl PasswordAsking {
    fn for_change<Fu>(
        words: &'static PasswordAsked,
        asking: RwSignal<Option<Asked>>,
        answer: impl Fn(String) -> Fu + 'static,
    ) -> Self
    where
        Fu: Future<Output = Result<(), ApiError>> + 'static,
    {
        let password = RwSignal::new(String::new());
        let refused = Refused::new();
        let answering = Act::new(move |(), _: Here| {
            refused.clear();
            let answered = answer(password.get_untracked());

            async move {
                if let Err(failed) = answered.await {
                    refused.tell(failed);
                }
            }
        });

        Self {
            words,
            asking,
            password,
            refused,
            answering,
        }
    }

    fn view(self) -> impl IntoView {
        html::section().class("asking").child(
            html::form()
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    self.answering.start(());
                })
                .child((
                    html::p().class("hint").child(speech::said(self.words.hint)),
                    self.password_field(),
                    self.refused.shown(),
                    self.buttons(),
                )),
        )
    }

    fn password_field(self) -> impl IntoView {
        let password = self.password;

        html::label().class("field").child((
            html::span().child(speech::said("security-password")),
            html::input()
                .r#type("password")
                .attr("autocomplete", "current-password")
                .required(true)
                .prop("value", move || password.get())
                .on(ev::input, move |event| {
                    password.set(event_target_value(&event))
                }),
        ))
    }

    fn buttons(self) -> impl IntoView {
        html::div().class("buttons").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.asking.set(None))
                .child(speech::said("two-step-cancel")),
            html::button()
                .r#type("submit")
                .class(if self.words.danger {
                    "danger"
                } else {
                    "primary"
                })
                .attr("aria-busy", move || self.answering.busy())
                .child(speech::said(self.words.confirming)),
        ))
    }
}

fn keeping(codes: Vec<String>, notice: &'static str, step: RwSignal<Step>) -> impl IntoView {
    let written = codes.join("\n");
    let to_copy = written.clone();

    (
        html::p()
            .class("notice")
            .role("status")
            .child(speech::said(notice)),
        html::h1().child(speech::said("two-step-codes-heading")),
        html::p()
            .class("hint")
            .child(speech::said("two-step-codes-hint")),
        html::ol().class("recovery-codes").child(
            codes
                .into_iter()
                .map(|code| html::li().child(code))
                .collect_view(),
        ),
        html::div().class("buttons").child((
            html::a()
                .class("button")
                .attr(
                    "href",
                    format!(
                        "data:text/plain;charset=utf-8,{}",
                        String::from(js_sys::encode_uri_component(&format!("{written}\n")))
                    ),
                )
                .attr("download", "weaveling-recovery-codes.txt")
                .child(speech::said("two-step-codes-download")),
            copy_button("two-step-codes-copy", to_copy),
            html::button()
                .r#type("button")
                .on(ev::click, |_| _ = window().print())
                .child(speech::said("two-step-codes-print")),
        )),
        codes_kept(step),
    )
}

/// The box that says the codes are kept, and the button that goes on only once it is ticked.
fn codes_kept(step: RwSignal<Step>) -> impl IntoView {
    let kept = RwSignal::new(false);

    html::div().class("done").child((
        html::label().class("kept").child((
            html::input()
                .r#type("checkbox")
                .prop("checked", move || kept.get())
                .on(ev::change, move |event| {
                    kept.set(event_target_checked(&event))
                }),
            html::span().child(speech::said("two-step-codes-kept")),
        )),
        html::button()
            .r#type("button")
            .class("primary")
            .prop("disabled", move || !kept.get())
            .on(ev::click, move |_| step.set(Step::Overview))
            .child(speech::said("two-step-done")),
    ))
}

fn qr_code(text: &str) -> Option<impl IntoView + use<>> {
    let drawn = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let size = drawn.size();
    let side = size + 2 * QUIET_ZONE;
    let dark: String = (0..size)
        .flat_map(|y| (0..size).map(move |x| (x, y)))
        .filter(|&(x, y)| drawn.get_module(x, y))
        .map(|(x, y)| format!("M{} {}h1v1h-1z", x + QUIET_ZONE, y + QUIET_ZONE))
        .collect();

    Some(view! {
        <svg
            class="qr-code"
            viewBox=format!("0 0 {side} {side}")
            role="img"
            aria-label=speech::said("two-step-qr")
        >
            <path d=dark />
        </svg>
    })
}

fn grouped(secret: &str) -> String {
    secret
        .as_bytes()
        .chunks(4)
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: &str, signs_in_alone: bool) -> HeldKey {
        HeldKey {
            id: id.to_owned(),
            name: id.to_owned(),
            since: time::macros::datetime!(2026-12-18 10:00 UTC),
            signs_in_alone,
        }
    }

    #[test]
    fn a_key_to_type_is_shown_in_groups_of_four() {
        // expect: 32 characters read as eight groups
        assert_eq!(
            grouped("JBSWY3DPEHPK3PXPKZ4M2QHTJBSWY3DP"),
            "JBSW Y3DP EHPK 3PXP KZ4M 2QHT JBSW Y3DP"
        );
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

    #[test]
    fn each_reason_the_browser_made_no_key_is_said_in_its_own_words() {
        // expect: a cancelled key, one held already and a failure are each told apart
        assert_eq!(not_made_said(NoKey::Cancelled), "key-not-made");
        assert_eq!(not_made_said(NoKey::HeldAlready), "key-held-here");
        assert_eq!(not_made_said(NoKey::Failed), "key-failed");
    }
}
