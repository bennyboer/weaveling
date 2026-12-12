use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::act::{Act, Here};
use crate::dialog;
use crate::guests::consents;
use crate::guests::forgetting;
use crate::guests::service;
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
use crate::problem;
use crate::quiet_note::QuietNote;
use crate::route;
use crate::speech;

/// The guest's name in the masthead, opening their menu: another name, leaving on this device,
/// and being forgotten.
/// Where they left an address, also their own link sent again, whether they are mailed when mentioned,
/// and whether the authors may invite them again.
pub fn guest_menu(name: String, left_email: bool, consents: Vec<String>) -> impl IntoView {
    let name = RwSignal::new(name);
    let given = |consent: consents::Consent| {
        RwSignal::new(consents.iter().any(|given| given == consent.purpose))
    };
    let mentions_by_mail = given(consents::MENTIONS_BY_MAIL);
    let invite_again = given(consents::INVITE_AGAIN);
    let open = RwSignal::new(false);
    let renaming = RwSignal::new(false);
    let forgetting = RwSignal::new(false);
    let note = expect_context::<QuietNote>();
    let clicking_away = window_event_listener(ev::click, move |_| open.set(false));
    let escaping = window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            open.set(false);
        }
    });
    on_cleanup(move || {
        clicking_away.remove();
        escaping.remove();
    });

    html::div()
        .class("account guest-menu")
        .on(ev::click, |event| event.stop_propagation())
        .child((
            html::button()
                .r#type("button")
                .class("guest-name")
                .attr("aria-label", move || {
                    speech::say_about("guest-menu", "name", &name.get())
                })
                .attr("aria-haspopup", "menu")
                .attr("aria-expanded", move || open.get().to_string())
                .on(ev::click, move |_| open.update(|open| *open = !*open))
                .child(move || name.get()),
            move || {
                open.get().then(|| {
                    html::div().class("menu").role("menu").child((
                        html::p().class("account-name").child(move || name.get()),
                        html::hr(),
                        item(Icon::Person, "guest-rename", move || {
                            open.set(false);
                            renaming.set(true);
                        }),
                        left_email.then(|| {
                            (
                                item(Icon::Link, "guest-send-link", move || {
                                    open.set(false);
                                    send_own_link(note);
                                }),
                                consents::menu_item(
                                    consents::MENTIONS_BY_MAIL,
                                    mentions_by_mail,
                                    note,
                                ),
                                consents::menu_item(consents::INVITE_AGAIN, invite_again, note),
                            )
                        }),
                        item(Icon::SignOut, "guest-leave", move || leave(note)),
                        html::hr(),
                        html::button()
                            .r#type("button")
                            .role("menuitem")
                            .class("danger")
                            .on(ev::click, move |_| {
                                open.set(false);
                                forgetting.set(true);
                            })
                            .child((icons::mark(Icon::Trash), speech::said("guest-forget"))),
                    ))
                })
            },
            move || {
                renaming
                    .get()
                    .then(|| rename_dialog(name, move || renaming.set(false)))
            },
            move || {
                forgetting
                    .get()
                    .then(|| forgetting::forget_me_dialog(move || forgetting.set(false)))
            },
        ))
}

fn item(icon: Icon, named: &'static str, chosen: impl Fn() + 'static) -> impl IntoView {
    html::button()
        .r#type("button")
        .role("menuitem")
        .on(ev::click, move |_| chosen())
        .child((icons::mark(icon), speech::said(named)))
}

/// Has the guest's own link sent again to the address they joined with, telling them it is on its way.
fn send_own_link(note: QuietNote) {
    task::spawn_local(async move {
        note.tell(match service::send_own_link().await {
            Ok(()) => speech::say("guest-link-sent"),
            Err(_) => speech::say("guest-link-not-sent"),
        });
    });
}

/// Ends the guest's session on this device alone, and leaves the guest's view for the page saying how to come back.
pub(crate) fn leave(note: QuietNote) {
    task::spawn_local(async move {
        match service::leave().await {
            Ok(()) => _ = window().location().assign(route::GUEST_READING),
            Err(_) => note.tell(speech::say("guest-not-left")),
        }
    });
}

fn rename_dialog(
    name: RwSignal<String>,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let asked = RwSignal::new(name.get_untracked());
    let failed = RwSignal::new(None::<ApiError>);
    let renaming = Act::new(move |(), here: Here| {
        let wanted = asked.get_untracked().trim().to_owned();

        async move {
            match service::rename(&wanted).await {
                Ok(()) => {
                    if here.still() {
                        name.set(wanted);
                        close();
                    }
                }
                Err(failure) => _ = failed.try_set(Some(failure)),
            }
        }
    });
    let blank = move || asked.with(|wanted| wanted.trim().is_empty());

    dialog::modal(
        Signal::derive(speech::said("guest-rename")),
        "guest-rename",
        close,
        (
            html::label().class("field").child((
                html::span()
                    .class("label")
                    .child(speech::said("guest-name")),
                html::input()
                    .r#type("text")
                    .attr("autocomplete", "name")
                    .prop("value", move || asked.get())
                    .on(ev::input, move |event| {
                        asked.set(event_target_value(&event))
                    })
                    .on(ev::keydown, move |event| {
                        if event.key() == "Enter" && !blank() {
                            renaming.start(());
                        }
                    }),
            )),
            move || failed.get().map(problem::problem),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("cancel")),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .disabled(blank)
                    .attr("aria-busy", move || renaming.busy())
                    .on(ev::click, move |_| renaming.start(()))
                    .child(speech::said("guest-rename-save")),
            )),
        ),
    )
}
