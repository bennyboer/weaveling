use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::model::{GuestInvitation, InCopy, KnownGuest};
use crate::guests::row_menu;
use crate::guests::service;
use crate::http::ApiError;
use crate::moment;
use crate::problem::Refused;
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
    /// The known guest whose row menu is open, if any.
    menu: RwSignal<Option<String>>,
    pub(crate) failed: Refused,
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
            failed: Refused::new(),
        };
        task::spawn_local(async move {
            match service::known_guests_around(&copy).await {
                Ok(listed) => _ = known.listed.try_set(Some(listed)),
                Err(failure) => known.failed.tell(failure),
            }
        });

        known
    }

    /// Those to suggest for what is being typed, leaving out those picked already.
    pub(crate) fn suggested(self, typed: &str, picked: &[String]) -> Vec<KnownGuest> {
        self.listed.with(|listed| {
            crate::guests::known_guests::suggested_among(
                listed.as_deref().unwrap_or_default(),
                typed,
                picked,
            )
        })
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

    /// Closes any row menu.
    pub(crate) fn close_menu(self) {
        self.menu.set(None);
    }

    /// Opens a known guest's row menu, or closes it where it is open.
    fn turn_menu(self, known: &str) {
        self.menu.update(|menu| {
            *menu = (menu.as_deref() != Some(known)).then(|| known.to_owned());
        });
    }

    fn menu_open_for(self, known: &str) -> bool {
        self.menu.with(|menu| menu.as_deref() == Some(known))
    }

    /// The id of whoever's removal is asked about.
    fn asked_about(self) -> String {
        self.asking
            .with_untracked(|asking| asking.as_ref().map(|removing| removing.id.clone()))
            .unwrap_or_default()
    }

    /// Keeps whoever's removal was asked about.
    fn keep(self) {
        self.asking.set(None);
    }

    fn ask_about(self, id: String, name: String) {
        self.menu.set(None);
        self.asking.set(Some(Removing { id, name }));
    }

    /// Invites someone to the copy, marks them invited in the list held here,
    /// and hands on the links made for them, as the server's lists catch up only a moment later.
    fn invite(self, known: String, made: impl Fn(Vec<GuestInvitation>) + 'static) {
        self.failed.clear();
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
                Err(failure) => self.failed.tell(failure),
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
        self.failed.clear();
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
                Err(failure) => self.failed.tell(failure),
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
                        .map(|guest| KnownRow::of(guest, known).view(made))
                        .collect::<Vec<_>>(),
                )
                .into_any()
        }
    }
}

/// What the dialog shows in place of the lists while someone's removal is asked about:
/// removing them only from the list, or entirely, each told what it means, or keeping them.
pub(crate) fn removing(known: KnownGuests) -> impl IntoView {
    html::div().class("removing").child((
        html::div().class("choice").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| known.forget(known.asked_about()))
                .child(speech::said("known-remove-only")),
            html::p().child(speech::said("known-remove-only-hint")),
        )),
        html::div().class("choice").child((
            html::button()
                .r#type("button")
                .class("danger")
                .on(ev::click, move |_| {
                    known.forget_entirely(known.asked_about())
                })
                .child(speech::said("known-remove-entirely")),
            html::p().child(speech::said("known-remove-entirely-hint")),
        )),
        html::div().class("dialog-actions").child(
            html::button()
                .r#type("button")
                .on(ev::click, move |_| known.keep())
                .child(speech::said("known-keep")),
        ),
    ))
}

/// One known guest: their name, the copies they joined, when they were last contacted,
/// and how they are reached; and whether they are invited to the copy or in it, or else a way to invite them.
#[derive(Clone, Copy)]
struct KnownRow {
    guest: StoredValue<KnownGuest>,
    /// The name they are shown with, or that their account is gone.
    name: StoredValue<String>,
    known: KnownGuests,
}

impl KnownRow {
    fn of(guest: KnownGuest, known: KnownGuests) -> Self {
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

    fn id(self) -> String {
        self.guest.with_value(|guest| guest.id.clone())
    }

    /// Asks whether to remove them.
    fn ask(self) {
        self.known.ask_about(self.id(), self.name.get_value());
    }

    fn view(
        self,
        made: impl Fn(Vec<GuestInvitation>) + Copy + Send + Sync + 'static,
    ) -> impl IntoView {
        let open = Memo::new(move |_| self.known.menu_open_for(&self.id()));
        let labelled = self
            .name
            .with_value(|name| speech::say_about("links-more", "link", name));

        html::li().class("link").child((
            self.what(),
            html::div()
                .class("acts")
                .on(ev::click, |event| event.stop_propagation())
                .child((
                    self.in_copy(made),
                    html::button()
                        .r#type("button")
                        .class("quiet wide")
                        .on(ev::click, move |_| self.ask())
                        .child(speech::said("known-remove")),
                    row_menu::row_menu(
                        labelled,
                        open,
                        move || self.known.turn_menu(&self.id()),
                        move || row_menu::row_menu_item("known-remove", true, move || self.ask()),
                    ),
                )),
        ))
    }

    /// Their name, the copies they joined, when they were last contacted, and how they are reached.
    fn what(self) -> impl IntoView {
        self.guest.with_value(|guest| {
            let mut contacted = FluentArgs::new();
            contacted.set("day", moment::human_day(guest.last_contacted_at));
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
                            html::span().class("chip").child(speech::say_about(
                                "known-copy",
                                "copy",
                                copy,
                            ))
                        })
                        .collect::<Vec<_>>(),
                    html::span()
                        .class("chip")
                        .child(speech::say_with("known-contacted", &contacted)),
                    reached.map(|reached| html::span().class("chip").child(reached)),
                )),
            ))
        })
    }

    /// Where they stand in the copy: in it, invited to it, or else a way to invite them.
    fn in_copy(
        self,
        made: impl Fn(Vec<GuestInvitation>) + Copy + Send + Sync + 'static,
    ) -> impl IntoView {
        let named = self.known.copy_name.get_value();

        match self.guest.with_value(|guest| guest.in_copy) {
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
                .on(ev::click, move |_| self.known.invite(self.id(), made))
                .child(speech::say_about("known-invite", "copy", &named))
                .into_any(),
        }
    }
}

/// The known guests whose name, or a word of it, begins with what is typed, whatever its case,
/// leaving out those picked already and those invited to the copy or in it.
/// Only the name is matched, never an address, so typing an address never tells that someone is known.
pub(crate) fn suggested_among(
    listed: &[KnownGuest],
    typed: &str,
    picked: &[String],
) -> Vec<KnownGuest> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() {
        return Vec::new();
    }

    listed
        .iter()
        .filter(|guest| guest.in_copy.is_none() && !picked.contains(&guest.id))
        .filter(|guest| {
            guest
                .name
                .as_deref()
                .is_some_and(|name| crate::people_field::name_fits(name, &typed))
        })
        .take(crate::people_field::SUGGESTED_AT_MOST)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;

    fn known(id: &str, name: Option<&str>, in_copy: Option<InCopy>) -> KnownGuest {
        KnownGuest {
            id: id.to_owned(),
            name: name.map(str::to_owned),
            with_account: false,
            copies: Vec::new(),
            last_contacted_at: OffsetDateTime::UNIX_EPOCH,
            invited_address: Some(format!("{id}@example.org")),
            in_copy,
        }
    }

    fn ids(suggested: &[KnownGuest]) -> Vec<&str> {
        suggested.iter().map(|guest| guest.id.as_str()).collect()
    }

    #[test]
    fn a_known_guest_is_suggested_by_the_start_of_any_word_of_their_name_whatever_its_case() {
        // given: priya sharma, prim, and lena
        let listed = [
            known("priya", Some("Priya Sharma"), None),
            known("prim", Some("Prim"), None),
            known("lena", Some("Lena"), None),
        ];

        // expect: the start of a first name or a last name finds them, in any case
        assert_eq!(
            ids(&suggested_among(&listed, "pri", &[])),
            ["priya", "prim"]
        );
        assert_eq!(ids(&suggested_among(&listed, "SHAR", &[])), ["priya"]);
        // and: nothing typed, or the middle of a name, finds nobody
        assert!(suggested_among(&listed, "  ", &[]).is_empty());
        assert!(suggested_among(&listed, "riya", &[]).is_empty());
    }

    #[test]
    fn an_address_finds_nobody_even_one_a_known_guest_was_invited_by() {
        // given: priya, invited by her address
        let listed = [known("priya", Some("Priya"), None)];

        // expect: typing her address suggests nobody
        assert!(suggested_among(&listed, "priya@example.org", &[]).is_empty());
    }

    #[test]
    fn whoever_is_picked_invited_or_in_the_copy_or_nameless_is_not_suggested() {
        // given: priya picked already, prim invited, pia in the copy, and an account deleted since
        let listed = [
            known("priya", Some("Priya"), None),
            known("prim", Some("Prim"), Some(InCopy::Invited)),
            known("pia", Some("Pia"), Some(InCopy::Joined)),
            known("gone", None, None),
            known("pino", Some("Pino"), None),
        ];

        // expect: only pino is suggested
        assert_eq!(
            ids(&suggested_among(&listed, "p", &["priya".to_owned()])),
            ["pino"]
        );
    }

    #[test]
    fn no_more_than_five_are_suggested() {
        // given: seven named alike
        let listed: Vec<KnownGuest> = (0..7)
            .map(|at| known(&format!("ann_{at}"), Some("Ann"), None))
            .collect();

        // expect: five are suggested
        assert_eq!(suggested_among(&listed, "an", &[]).len(), 5);
    }
}
