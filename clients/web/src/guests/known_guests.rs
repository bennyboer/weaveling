use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::model::{GuestInvitation, InCopy, KnownGuest};
use crate::guests::row_menu;
use crate::guests::service;
use crate::http::ApiError;
use crate::moment;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

/// Someone whose removal is asked about, by their id and the name they are shown with.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Removing {
    id: String,
    name: String,
}

/// The project's known guests as the links dialog holds them.
/// It holds the copy they may be invited to and its name, the list once asked for,
/// whose removal is being asked, and what last failed.
#[derive(Clone, Copy)]
pub(crate) struct KnownGuests {
    copy: StoredValue<ReadingCopyId>,
    copy_name: StoredValue<String>,
    listed: RwSignal<Option<Vec<KnownGuest>>>,
    asking: RwSignal<Option<Removing>>,
    pub(crate) menu: RwSignal<Option<String>>,
    pub(crate) failed: RwSignal<Option<ApiError>>,
}

impl KnownGuests {
    /// Asks for the known guests of the project the copy belongs to.
    pub(crate) fn of(copy: ReadingCopyId, copy_name: String) -> Self {
        let known = Self {
            copy: StoredValue::new(copy.clone()),
            copy_name: StoredValue::new(copy_name),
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

    /// The dialog's title while someone's removal is asked about, such as "Remove Lena?".
    pub(crate) fn removing_title(self) -> Option<String> {
        self.asking.with(|asking| {
            asking
                .as_ref()
                .map(|removing| speech::say_about("known-remove-asked", "name", &removing.name))
        })
    }

    fn ask_about(self, id: String, name: String) {
        self.menu.set(None);
        self.asking.set(Some(Removing { id, name }));
    }

    /// Invites someone to the copy, marks them invited in the list held here,
    /// and hands on the links made for them, as the server's lists catch up only a moment later.
    fn invite(self, known: String, made: impl Fn(Vec<GuestInvitation>) + 'static) {
        self.failed.set(None);
        let copy = self.copy.get_value();
        task::spawn_local(async move {
            match service::invite_known_guest(&copy, &known).await {
                Ok(invitations) => {
                    _ = self.listed.try_update(|listed| {
                        if let Some(invited) =
                            listed.iter_mut().flatten().find(|held| held.id == known)
                        {
                            invited.in_copy = Some(InCopy::Invited);
                        }
                    });
                    made(invitations);
                }
                Err(failure) => _ = self.failed.try_set(Some(failure)),
            }
        });
    }

    /// Forgets someone, who keeps reading where they joined.
    fn forget(self, known: String) {
        self.gone(known.clone(), async move {
            service::forget_known_guest(&known).await
        });
    }

    /// Forgets someone as if they had asked to be forgotten.
    fn forget_entirely(self, known: String) {
        self.gone(known.clone(), async move {
            service::forget_known_guest_entirely(&known).await
        });
    }

    /// Takes someone out of the list held here once the guests forgot them.
    fn gone(self, known: String, forgotten: impl Future<Output = Result<(), ApiError>> + 'static) {
        self.failed.set(None);
        task::spawn_local(async move {
            match forgotten.await {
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
/// Each one can be invited to the copy, unless they are in it already, and removed, which is asked first.
/// The links made by inviting are handed on.
pub(crate) fn known_guests(
    known: KnownGuests,
    made: impl Fn(Vec<GuestInvitation>) + Copy + Send + Sync + 'static,
) -> impl IntoView {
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
                        .map(|guest| crate::guests::known_guests::someone(guest, known, made))
                        .collect::<Vec<_>>(),
                )
                .into_any()
        }
    }
}

/// What the dialog shows in place of the lists while someone's removal is asked about:
/// removing them only from the list, or entirely, each told what it means, or keeping them.
pub(crate) fn removing(known: KnownGuests) -> impl IntoView {
    let id = move || {
        known
            .asking
            .with_untracked(|asking| asking.as_ref().map(|removing| removing.id.clone()))
            .unwrap_or_default()
    };

    html::div().class("removing").child((
        html::div().class("choice").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| known.forget(id()))
                .child(speech::said("known-remove-only")),
            html::p().child(speech::said("known-remove-only-hint")),
        )),
        html::div().class("choice").child((
            html::button()
                .r#type("button")
                .class("danger")
                .on(ev::click, move |_| known.forget_entirely(id()))
                .child(speech::said("known-remove-entirely")),
            html::p().child(speech::said("known-remove-entirely-hint")),
        )),
        html::div().class("dialog-actions").child(
            html::button()
                .r#type("button")
                .on(ev::click, move |_| known.asking.set(None))
                .child(speech::said("known-keep")),
        ),
    ))
}

/// One known guest: their name, the copies they joined, when they were last contacted,
/// and how they are reached; and whether they are invited to the copy or in it, or else a way to invite them.
fn someone(
    guest: KnownGuest,
    known: KnownGuests,
    made: impl Fn(Vec<GuestInvitation>) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let name = guest
        .name
        .clone()
        .unwrap_or_else(|| speech::say("joined-former-account"));
    let mut contacted = FluentArgs::new();
    contacted.set("day", moment::human_day(guest.last_contacted_at));
    let labelled = speech::say_about("links-more", "link", &name);
    let id = StoredValue::new(guest.id.clone());
    let shown_as = StoredValue::new(name.clone());
    let ask = move || known.ask_about(id.get_value(), shown_as.get_value());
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
        html::div()
            .class("acts")
            .on(ev::click, |event| event.stop_propagation())
            .child((
                crate::guests::known_guests::in_copy(guest.in_copy, id, known, made),
                html::button()
                    .r#type("button")
                    .class("quiet wide")
                    .on(ev::click, move |_| ask())
                    .child(speech::said("known-remove")),
                row_menu::row_menu(
                    labelled,
                    open,
                    move || {
                        known.menu.update(|menu| {
                            *menu =
                                id.with_value(|id| (menu.as_ref() != Some(id)).then(|| id.clone()))
                        })
                    },
                    move || row_menu::row_menu_item("known-remove", true, ask),
                ),
            )),
    ))
}

/// Where a known guest stands in the copy: in it, invited to it, or else a way to invite them.
fn in_copy(
    standing: Option<InCopy>,
    id: StoredValue<String>,
    known: KnownGuests,
    made: impl Fn(Vec<GuestInvitation>) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let named = known.copy_name.get_value();

    match standing {
        Some(InCopy::Joined) => html::span()
            .class("in-copy")
            .child(speech::say_about("known-in-copy", "copy", &named))
            .into_any(),
        Some(InCopy::Invited) => html::span()
            .class("in-copy invited")
            .child(speech::said("known-invited"))
            .into_any(),
        None => html::button()
            .r#type("button")
            .on(ev::click, move |_| known.invite(id.get_value(), made))
            .child(speech::say_about("known-invite", "copy", &named))
            .into_any(),
    }
}
