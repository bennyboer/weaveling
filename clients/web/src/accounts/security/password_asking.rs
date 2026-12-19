use std::future::Future;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// A change that asks for the password first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    Drawing,
    TurningOff,
    SettingUp,
    AddingKey { passkey: bool },
}

/// The texts of a change that needs the password first.
/// They are a hint that says what the change does, and the label of the button that makes it.
pub(super) struct PasswordAsked {
    hint: &'static str,
    confirming: &'static str,
    danger: bool,
}

pub(super) const DRAWING: PasswordAsked = PasswordAsked {
    hint: "two-step-draw-codes-hint",
    confirming: "two-step-draw-codes",
    danger: false,
};

pub(super) const TURNING_OFF: PasswordAsked = PasswordAsked {
    hint: "two-step-turn-off-hint",
    confirming: "two-step-turn-off",
    danger: true,
};

pub(super) const SETTING_UP: PasswordAsked = PasswordAsked {
    hint: "two-step-set-up-password-hint",
    confirming: "security-password-go-on",
    danger: false,
};

pub(super) const ADDING_PASSKEY: PasswordAsked = PasswordAsked {
    hint: "security-add-passkey-hint",
    confirming: "security-password-go-on",
    danger: false,
};

pub(super) const ADDING_KEY: PasswordAsked = PasswordAsked {
    hint: "security-add-key-hint",
    confirming: "security-password-go-on",
    danger: false,
};

/// The password asked right in the page before a change, with what the change does and what failed.
#[derive(Clone, Copy)]
pub(super) struct PasswordAsking {
    words: &'static PasswordAsked,
    asking: RwSignal<Option<Asked>>,
    password: RwSignal<String>,
    refused: Refused,
    answering: Act,
}

impl PasswordAsking {
    pub(super) fn for_change<Fu>(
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

    pub(super) fn view(self) -> impl IntoView {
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
