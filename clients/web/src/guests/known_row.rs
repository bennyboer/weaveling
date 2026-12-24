use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::guests::known_guests::KnownGuests;
use crate::guests::model::{GuestInvitation, InReadingCopy, KnownGuest, KnownGuestId};
use crate::guests::row_menu;
use crate::shared::browser::moment;
use crate::speech;

/// One known guest: their name, the copies they joined, when they were last contacted,
/// and how they are reached; and whether they are invited to the copy or in it, or else a way to invite them.
#[derive(Clone, Copy)]
pub(crate) struct KnownRow {
    guest: StoredValue<KnownGuest>,
    /// The name they are shown with, or that their account is gone.
    name: StoredValue<String>,
    known: KnownGuests,
}

impl KnownRow {
    pub(crate) fn of(guest: KnownGuest, known: KnownGuests) -> Self {
        let name = guest
            .name
            .clone()
            .unwrap_or_else(|| speech::say("joined-former-account"));

        Self {
            guest: StoredValue::new(guest),
            name: StoredValue::new(name),
            known,
        }
    }

    fn id(self) -> KnownGuestId {
        self.guest.with_value(|guest| guest.id.clone())
    }

    /// Asks whether to remove them.
    fn ask(self) {
        self.known.ask_about(self.id(), self.name.get_value());
    }

    pub(crate) fn view(
        self,
        made: impl Fn(Vec<GuestInvitation>) + Copy + Send + Sync + 'static,
    ) -> impl IntoView {
        let open = Memo::new(move |_| self.known.menu.is_open(&self.id()));
        let labelled = self
            .name
            .with_value(|name| speech::say_with("links-more", &[("link", name.as_str().into())]));

        html::li().class("link").child((
            self.what(),
            html::div()
                .class("acts")
                .on(ev::click, crate::shared::components::clicks::kept_inside)
                .child((
                    self.in_reading_copy(made),
                    html::button()
                        .r#type("button")
                        .class("quiet wide")
                        .on(ev::click, move |_| self.ask())
                        .child(speech::said("known-remove")),
                    row_menu::row_menu(
                        labelled,
                        open,
                        move || self.known.menu.toggle(&self.id()),
                        move || row_menu::row_menu_item("known-remove", true, move || self.ask()),
                    ),
                )),
        ))
    }

    /// Their name, the copies they joined, when they were last contacted, and how they are reached.
    fn what(self) -> impl IntoView {
        self.guest.with_value(|guest| {
            let reached = match (guest.with_account, guest.invited_address.clone()) {
                (true, _) => Some(speech::say("known-with-account")),
                (false, Some(address)) => Some(address),
                (false, None) => None,
            };

            html::div().class("what").child((
                html::b().child(self.name.get_value()),
                html::div().class("facts").child((
                    guest
                        .copies
                        .iter()
                        .map(|copy| {
                            html::span().class("chip").child(speech::say_with(
                                "known-copy",
                                &[("copy", copy.as_str().into())],
                            ))
                        })
                        .collect::<Vec<_>>(),
                    html::span().class("chip").child(speech::say_with(
                        "known-contacted",
                        &[("day", moment::human_day(guest.last_contacted_at).into())],
                    )),
                    reached.map(|reached| html::span().class("chip").child(reached)),
                )),
            ))
        })
    }

    /// Where they stand in the copy: in it, invited to it, or else a way to invite them.
    fn in_reading_copy(
        self,
        made: impl Fn(Vec<GuestInvitation>) + Copy + Send + Sync + 'static,
    ) -> impl IntoView {
        let named = self.known.copy_name.get_value();

        match self.guest.with_value(|guest| guest.in_reading_copy) {
            Some(InReadingCopy::Joined) => html::span()
                .class("in-copy")
                .child(speech::say_with(
                    "known-in-copy",
                    &[("copy", named.as_str().into())],
                ))
                .into_any(),
            Some(InReadingCopy::Invited) => html::span()
                .class("in-copy invited")
                .child(speech::said("known-invited"))
                .into_any(),
            None => html::button()
                .r#type("button")
                .on(ev::click, move |_| self.known.invite(self.id(), made))
                .child(speech::say_with(
                    "known-invite",
                    &[("copy", named.as_str().into())],
                ))
                .into_any(),
        }
    }
}
