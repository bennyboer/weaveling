use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::consents;
use crate::guests::forgetting;
use crate::guests::service;
use crate::shared::browser::route;
use crate::shared::components::dialog;
use crate::shared::components::disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::components::quiet_note::QuietNote;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// The guest's name in the masthead, opening their menu: another name, leaving on this device,
/// and being forgotten.
/// Where they left an address, also their own link sent again, whether they are mailed when mentioned,
/// and whether the authors may invite them again.
pub fn guest_menu(name: String, left_email: bool, consents: Vec<String>) -> impl IntoView {
    GuestMenu::of(name, left_email, &consents).view()
}

/// The guest's menu, as `guest_menu` tells: their name, the consents they gave, whether it is open,
/// and which of its dialogs is.
#[derive(Clone, Copy)]
struct GuestMenu {
    name: RwSignal<String>,
    left_email: bool,
    mentions_by_mail: RwSignal<bool>,
    invite_again: RwSignal<bool>,
    open: RwSignal<bool>,
    button: NodeRef<html::Button>,
    renaming: RwSignal<bool>,
    forgetting: RwSignal<bool>,
    note: QuietNote,
}

impl GuestMenu {
    fn of(name: String, left_email: bool, consents: &[String]) -> Self {
        let given = |consent: consents::Consent| {
            RwSignal::new(consents.iter().any(|given| given == consent.purpose))
        };
        let menu = Self {
            name: RwSignal::new(name),
            left_email,
            mentions_by_mail: given(consents::MENTIONS_BY_MAIL),
            invite_again: given(consents::INVITE_AGAIN),
            open: RwSignal::new(false),
            button: NodeRef::new(),
            renaming: RwSignal::new(false),
            forgetting: RwSignal::new(false),
            note: expect_context::<QuietNote>(),
        };
        menu.close_when_left();

        menu
    }

    /// Closes the menu once a click lands elsewhere, or Escape is pressed outside it.
    fn close_when_left(self) {
        let clicking_away = window_event_listener(ev::click, move |_| self.open.set(false));
        let escaping = window_event_listener(ev::keydown, move |event| {
            if event.key() == "Escape" {
                self.open.set(false);
            }
        });
        on_cleanup(move || {
            clicking_away.remove();
            escaping.remove();
        });
    }

    /// Closes the menu, and gives the focus back to the guest's name.
    fn close(self) {
        self.open.set(false);
        disclosure::focus_given_back(self.button);
    }

    fn rename(self) {
        self.close();
        self.renaming.set(true);
    }

    fn send_own_link(self) {
        self.close();
        crate::guests::menu::send_own_link(self.note);
    }

    fn forget(self) {
        self.close();
        self.forgetting.set(true);
    }

    fn view(self) -> impl IntoView {
        let name = self.name;

        html::div()
            .class("account guest-menu")
            .on(ev::click, crate::shared::components::clicks::kept_inside)
            .on(
                ev::keydown,
                disclosure::closed_on_escape(
                    move || self.open.get_untracked(),
                    move || self.open.set(false),
                    self.button,
                ),
            )
            .child((
                html::button()
                    .node_ref(self.button)
                    .r#type("button")
                    .class("guest-name")
                    .attr("aria-label", move || {
                        speech::say_with("guest-menu", &[("name", name.get().into())])
                    })
                    .attr("aria-expanded", move || self.open.get().to_string())
                    .on(ev::click, move |_| self.open.update(|open| *open = !*open))
                    .child(move || name.get()),
                move || self.open.get().then(|| self.menu()),
                move || {
                    self.renaming
                        .get()
                        .then(|| untrack(|| NewName::for_guest(name, self.renaming)).view())
                },
                move || {
                    self.forgetting
                        .get()
                        .then(|| forgetting::forget_me_dialog(move || self.forgetting.set(false)))
                },
            ))
    }

    fn menu(self) -> impl IntoView {
        html::div().class("menu").child((
            html::p()
                .class("account-name")
                .child(move || self.name.get()),
            html::hr(),
            item(Icon::Person, "guest-rename", move || self.rename()),
            self.left_email.then(|| {
                (
                    item(Icon::Link, "guest-send-link", move || self.send_own_link()),
                    consents::menu_item(
                        consents::MENTIONS_BY_MAIL,
                        self.mentions_by_mail,
                        self.note,
                    ),
                    consents::menu_item(consents::INVITE_AGAIN, self.invite_again, self.note),
                )
            }),
            item(Icon::SignOut, "guest-leave", move || {
                crate::guests::menu::leave(self.note)
            }),
            html::hr(),
            html::button()
                .r#type("button")
                .class("danger")
                .on(ev::click, move |_| self.forget())
                .child((icons::mark(Icon::Trash), speech::said("guest-forget"))),
        ))
    }
}

fn item(icon: Icon, named: &'static str, chosen: impl Fn() + 'static) -> impl IntoView {
    html::button()
        .r#type("button")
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

/// The dialog a guest gives themselves another name in.
#[derive(Clone, Copy)]
struct NewName {
    /// Whether the dialog is open.
    asking: RwSignal<bool>,
    /// The name as it is typed.
    typed: RwSignal<String>,
    failed: Refused,
    renaming: Act,
}

impl NewName {
    fn for_guest(name: RwSignal<String>, asking: RwSignal<bool>) -> Self {
        let typed = RwSignal::new(name.get_untracked());
        let failed = Refused::new();

        Self {
            asking,
            typed,
            failed,
            renaming: Act::new(move |(), here: Here| {
                let wanted = typed.get_untracked().trim().to_owned();

                async move {
                    match service::rename(&wanted).await {
                        Ok(()) => {
                            if here.still() {
                                name.set(wanted);
                                asking.set(false);
                            }
                        }
                        Err(failure) => failed.tell(failure),
                    }
                }
            }),
        }
    }

    fn blank(self) -> bool {
        self.typed.with(|wanted| wanted.trim().is_empty())
    }

    fn view(self) -> impl IntoView {
        let close = move || self.asking.set(false);

        dialog::modal(
            Signal::derive(speech::said("guest-rename")),
            "guest-rename",
            close,
            (
                self.field(),
                self.failed.shown(),
                dialog::actions(
                    close,
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .disabled(move || self.blank())
                        .attr("aria-busy", move || self.renaming.busy())
                        .on(ev::click, move |_| self.renaming.start(()))
                        .child(speech::said("guest-rename-save")),
                ),
            ),
        )
    }

    fn field(self) -> impl IntoView {
        html::label().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("guest-name")),
            html::input()
                .r#type("text")
                .attr("autocomplete", "name")
                .prop("value", move || self.typed.get())
                .on(ev::input, move |event| {
                    self.typed.set(event_target_value(&event))
                })
                .on(ev::keydown, move |event| {
                    if event.key() == "Enter" && !self.blank() {
                        self.renaming.start(());
                    }
                }),
        ))
    }
}
