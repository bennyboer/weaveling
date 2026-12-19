use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::act::Act;
use crate::dialog;
use crate::problem::Refused;
use crate::speech;

fn naming(key: &'static str, name: &str) -> String {
    let mut args = FluentArgs::new();
    args.set("name", name.to_owned());

    speech::say_with_args(key, &args)
}

fn name_field(name: RwSignal<String>) -> impl IntoView {
    html::label().class("field").child((
        html::span().child(speech::said("key-name")),
        html::input()
            .r#type("text")
            .attr("maxlength", "60")
            .attr("autocomplete", "off")
            .attr("placeholder", speech::said("key-name-example"))
            .required(true)
            .prop("value", move || name.get())
            .on(ev::input, move |event| name.set(event_target_value(&event))),
    ))
}

/// Asks for a name for the key the browser has just made.
/// The key is added only after it has a name.
pub fn naming_the_new_key(
    done: Act<String>,
    refused: Refused,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let name = RwSignal::new(String::new());

    dialog::modal(
        Signal::derive(|| speech::say("key-made-heading")),
        "naming-key",
        close,
        html::form()
            .on(ev::submit, move |event| {
                event.prevent_default();
                done.start(name.get_untracked());
            })
            .child((
                html::p().class("hint").child(speech::said("key-made-hint")),
                name_field(name),
                refused.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("key-made-dismiss")),
                    html::button()
                        .r#type("submit")
                        .class("primary")
                        .attr("aria-busy", move || done.busy())
                        .child(speech::said("key-made-done")),
                )),
            )),
    )
}

pub fn renaming(
    was: String,
    done: Act<String>,
    refused: Refused,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let title = naming("key-rename-heading", &was);
    let name = RwSignal::new(was);

    dialog::modal(
        Signal::derive(move || title.clone()),
        "renaming-key",
        close,
        html::form()
            .on(ev::submit, move |event| {
                event.prevent_default();
                done.start(name.get_untracked());
            })
            .child((
                name_field(name),
                refused.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("two-step-cancel")),
                    html::button()
                        .r#type("submit")
                        .class("primary")
                        .attr("aria-busy", move || done.busy())
                        .child(speech::said("key-rename-confirm")),
                )),
            )),
    )
}

/// The texts of a key change that needs the password first.
/// They are the dialog title, a hint that says what happens next, and the label of the button that makes the change.
pub struct PasswordAsked {
    pub heading: &'static str,
    pub hint: &'static str,
    pub confirm: &'static str,
    pub danger: bool,
}

pub const REMOVING: PasswordAsked = PasswordAsked {
    heading: "key-remove-heading",
    hint: "key-remove-hint",
    confirm: "key-remove-confirm",
    danger: true,
};

pub const PROMOTING: PasswordAsked = PasswordAsked {
    heading: "key-promote-heading",
    hint: "key-promote-hint",
    confirm: "key-promote-confirm",
    danger: false,
};

pub const DEMOTING: PasswordAsked = PasswordAsked {
    heading: "key-demote-heading",
    hint: "key-demote-hint",
    confirm: "key-demote-confirm",
    danger: false,
};

/// A key change that asks for the password first.
/// It holds the change's texts, the key's name, the act that makes the change,
/// what failed, and how the dialog closes.
pub struct KeyChangeAsked<'a, Close> {
    pub words: &'static PasswordAsked,
    pub named: &'a str,
    pub done: Act<String>,
    pub refused: Refused,
    pub close: Close,
}

/// Asks for the password before a key is changed.
/// The dialog also says what happens after the change.
pub fn asking_the_password(
    asked: KeyChangeAsked<'_, impl Fn() + Copy + Send + Sync + 'static>,
) -> impl IntoView {
    let KeyChangeAsked {
        words,
        named,
        done,
        refused,
        close,
    } = asked;
    let title = naming(words.heading, named);
    let password = RwSignal::new(String::new());

    dialog::modal(
        Signal::derive(move || title.clone()),
        "changing-key",
        close,
        html::form()
            .on(ev::submit, move |event| {
                event.prevent_default();
                done.start(password.get_untracked());
            })
            .child((
                html::p().class("hint").child(speech::said(words.hint)),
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
                )),
                refused.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("two-step-cancel")),
                    html::button()
                        .r#type("submit")
                        .class(if words.danger { "danger" } else { "primary" })
                        .attr("aria-busy", move || done.busy())
                        .child(speech::said(words.confirm)),
                )),
            )),
    )
}
