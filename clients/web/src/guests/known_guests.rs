use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::model::KnownGuest;
use crate::guests::row_menu;
use crate::guests::service;
use crate::http::ApiError;
use crate::moment;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

/// The project's known guests as the links dialog holds them.
/// It holds the list once asked for, whose removal is being asked, and what last failed.
#[derive(Clone, Copy)]
pub(crate) struct KnownGuests {
    listed: RwSignal<Option<Vec<KnownGuest>>>,
    asking: RwSignal<Option<String>>,
    pub(crate) menu: RwSignal<Option<String>>,
    pub(crate) failed: RwSignal<Option<ApiError>>,
}

impl KnownGuests {
    /// Asks for the known guests of the project the copy belongs to.
    pub(crate) fn of(copy: ReadingCopyId) -> Self {
        let known = Self {
            listed: RwSignal::new(None),
            asking: RwSignal::new(None),
            menu: RwSignal::new(None),
            failed: RwSignal::new(None),
        };
        task::spawn_local(async move {
            match service::known_guests_around(&copy).await {
                Ok(listed) => _ = known.listed.try_set(Some(listed)),
                Err(failure) => _ = known.failed.try_set(Some(failure)),
            }
        });

        known
    }

    /// How many there are, once it is known.
    pub(crate) fn count(self) -> Option<usize> {
        self.listed.with(|listed| listed.as_ref().map(Vec::len))
    }

    /// Removes someone, and takes them out of the list held here.
    fn remove(self, known: String) {
        self.failed.set(None);
        task::spawn_local(async move {
            match service::remove_known_guest(&known).await {
                Ok(()) => {
                    _ = self.asking.try_set(None);
                    _ = self.listed.try_update(|listed| {
                        if let Some(listed) = listed {
                            listed.retain(|held| held.id != known);
                        }
                    });
                }
                Err(failure) => _ = self.failed.try_set(Some(failure)),
            }
        });
    }
}

/// The project's known guests: whom its owners and authors may invite again.
/// Each one can be removed, which is asked first.
pub(crate) fn known_guests(known: KnownGuests) -> impl IntoView {
    move || match known.listed.get() {
        None => ().into_any(),
        Some(listed) => {
            if listed.is_empty() {
                return html::p()
                    .class("nothing-yet")
                    .child(speech::said("known-none"))
                    .into_any();
            }

            html::ul()
                .class("links known")
                .child(
                    listed
                        .into_iter()
                        .map(|guest| crate::guests::known_guests::someone(guest, known))
                        .collect::<Vec<_>>(),
                )
                .into_any()
        }
    }
}

/// One known guest: their name, the copies they joined, when they were last contacted,
/// and how they are reached.
fn someone(guest: KnownGuest, known: KnownGuests) -> impl IntoView {
    let name = guest
        .name
        .clone()
        .unwrap_or_else(|| speech::say("joined-former-account"));
    let mut contacted = FluentArgs::new();
    contacted.set("day", moment::human_day(guest.last_contacted_at));
    let mut asked_about = FluentArgs::new();
    asked_about.set("name", name.clone());
    let removing_asked = speech::say_with("known-remove-asked", &asked_about);
    let labelled = speech::say_about("links-more", "link", &name);
    let id = StoredValue::new(guest.id.clone());
    let asked = Memo::new(move |_| {
        known
            .asking
            .with(|asking| id.with_value(|id| asking.as_ref() == Some(id)))
    });
    let open = Memo::new(move |_| id.with_value(|id| known.menu.get().as_ref() == Some(id)));
    let reached = match (guest.with_account, guest.invited_address.clone()) {
        (true, _) => Some(speech::say("known-with-account")),
        (false, Some(address)) => Some(address),
        (false, None) => None,
    };

    html::li().class("link").child((
        html::div().class("what").child((
            html::b().child(name),
            html::div().class("facts").child((
                guest
                    .copies
                    .into_iter()
                    .map(|copy| {
                        html::span().class("chip").child(speech::say_about(
                            "known-copy",
                            "copy",
                            &copy,
                        ))
                    })
                    .collect::<Vec<_>>(),
                html::span()
                    .class("chip")
                    .child(speech::say_with("known-contacted", &contacted)),
                reached.map(|reached| html::span().class("chip").child(reached)),
            )),
        )),
        move || match asked.get() {
            false => html::div()
                .class("acts")
                .on(ev::click, |event| event.stop_propagation())
                .child((
                    html::button()
                        .r#type("button")
                        .class("quiet wide")
                        .on(ev::click, move |_| known.asking.set(Some(id.get_value())))
                        .child(speech::said("known-remove")),
                    row_menu::row_menu(
                        labelled.clone(),
                        open,
                        move || {
                            known.menu.update(|menu| {
                                *menu = id.with_value(|id| {
                                    (menu.as_ref() != Some(id)).then(|| id.clone())
                                })
                            })
                        },
                        move || {
                            row_menu::row_menu_item("known-remove", true, move || {
                                known.menu.set(None);
                                known.asking.set(Some(id.get_value()));
                            })
                        },
                    ),
                ))
                .into_any(),
            true => html::div()
                .class("acts asked")
                .child((
                    html::p().child(removing_asked.clone()),
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| known.asking.set(None))
                        .child(speech::said("known-keep")),
                    html::button()
                        .r#type("button")
                        .class("danger")
                        .on(ev::click, move |_| known.remove(id.get_value()))
                        .child(speech::said("known-remove-confirm")),
                ))
                .into_any(),
        },
    ))
}
