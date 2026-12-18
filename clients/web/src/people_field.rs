use email::EmailAddress;
use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use web_sys::{ClipboardEvent, KeyboardEvent};

use crate::speech;

/// How many people are suggested at once for what is typed.
pub(crate) const SUGGESTED_AT_MOST: usize = 5;

/// The addresses typed so far: those finished, each shown on its own,
/// and the one still being typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Addresses {
    finished: Vec<String>,
    typing: String,
}

impl Addresses {
    /// Takes in what the field holds now.
    /// Each address ended by a comma, a semicolon, a space or a new line is finished.
    /// What comes after the last of these is still being typed.
    fn typed(&mut self, written: &str) {
        match written.rsplit_once(ends_an_address) {
            Some((done, rest)) => {
                for address in done.split(ends_an_address) {
                    self.add(address);
                }
                self.typing = rest.to_owned();
            }
            None => self.typing = written.to_owned(),
        }
    }

    /// Finishes the address being typed, as pressing Enter or sending does.
    fn finish(&mut self) {
        let typing = std::mem::take(&mut self.typing);
        self.add(&typing);
    }

    fn remove(&mut self, address: &str) {
        self.finished.retain(|held| held != address);
    }

    /// Removes the address finished last, as Backspace in an empty field does.
    fn remove_last(&mut self) {
        self.finished.pop();
    }

    /// Every address to invite: those finished, and the one being typed.
    fn all(&self) -> Vec<String> {
        let typing = self.typing.trim();
        let mut all = self.finished.clone();
        if !typing.is_empty() {
            all.push(typing.to_owned());
        }

        all
    }

    /// The first finished address that is not an email address, to be told.
    fn first_broken(&self) -> Option<String> {
        self.finished
            .iter()
            .find(|address| !is_an_address(address))
            .cloned()
    }

    /// Whether these addresses and so many people picked beside them are more than the most invited at once.
    fn too_many(&self, picked: usize, most: usize) -> bool {
        self.all().len() + picked > most
    }

    /// Whether these addresses may be invited with so many people picked beside them:
    /// someone at least, not more than the most invited at once, and each address an email address.
    fn may_be_invited(&self, picked: usize, most: usize) -> bool {
        let all = self.all();

        all.len() + picked > 0
            && !self.too_many(picked, most)
            && all.iter().all(|address| is_an_address(address))
    }

    /// Adds an address unless it is blank or already there, in any case.
    fn add(&mut self, address: &str) {
        let address = address.trim();
        let known = self
            .finished
            .iter()
            .any(|held| held.eq_ignore_ascii_case(address));
        if !address.is_empty() && !known {
            self.finished.push(address.to_owned());
        }
    }
}

fn ends_an_address(sign: char) -> bool {
    sign == ',' || sign == ';' || sign.is_whitespace()
}

fn is_an_address(written: &str) -> bool {
    EmailAddress::new(written).is_ok()
}

/// Whether a name fits what is typed: a word of it begins with it, whatever the case.
/// A name only, never an address, so typing an address tells nothing of who is there.
pub(crate) fn name_fits(name: &str, typed: &str) -> bool {
    let typed = typed.trim().to_lowercase();

    !typed.is_empty()
        && name
            .to_lowercase()
            .split_whitespace()
            .any(|word| word.starts_with(&typed))
}

/// Someone picked to be invited, by their id and the name they are shown with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Picked {
    pub(crate) id: String,
    pub(crate) name: String,
}

/// A field of people to invite at once: addresses typed, each held on its own, and people picked by name,
/// together no more than the most invited at once.
#[derive(Clone, Copy)]
pub(crate) struct PeopleField {
    addresses: RwSignal<Addresses>,
    picked: RwSignal<Vec<Picked>>,
    most: StoredValue<usize>,
}

impl PeopleField {
    pub(crate) fn new(most: usize) -> Self {
        Self {
            addresses: RwSignal::new(Addresses::default()),
            picked: RwSignal::new(Vec::new()),
            most: StoredValue::new(most),
        }
    }

    /// How many are to be invited: the addresses and the people picked.
    pub(crate) fn count(self) -> usize {
        self.addresses.with(|addresses| addresses.all().len()) + self.picked.with(Vec::len)
    }

    /// Whether whoever is in the field may be invited.
    pub(crate) fn may_be_invited(self) -> bool {
        let picked = self.picked.with(Vec::len);

        self.addresses
            .with(|addresses| addresses.may_be_invited(picked, self.most.get_value()))
    }

    /// Whether any address is typed, finished or still being typed.
    pub(crate) fn has_addresses(self) -> bool {
        self.addresses
            .with(|addresses| !addresses.all().is_empty() || !addresses.typing.trim().is_empty())
    }

    /// Whether anyone is picked by name.
    pub(crate) fn has_picked(self) -> bool {
        self.picked.with(|picked| !picked.is_empty())
    }

    /// The addresses to invite, the one being typed finished first.
    pub(crate) fn emails(self) -> Vec<String> {
        self.addresses.update(Addresses::finish);

        self.addresses.with_untracked(Addresses::all)
    }

    /// The ids of the people picked.
    pub(crate) fn picked_ids(self) -> Vec<String> {
        self.picked
            .with_untracked(|picked| picked.iter().map(|each| each.id.clone()).collect())
    }

    /// The ids of the people picked, followed as they change.
    pub(crate) fn picked_ids_tracked(self) -> Vec<String> {
        self.picked
            .with(|picked| picked.iter().map(|each| each.id.clone()).collect())
    }

    /// What is being typed now, to suggest people for.
    pub(crate) fn typing(self) -> String {
        self.addresses.with(|addresses| addresses.typing.clone())
    }

    /// Picks someone suggested, in place of what was being typed.
    pub(crate) fn pick(self, id: String, name: String) {
        self.picked
            .update(|picked| picked.push(Picked { id, name }));
        self.addresses.update(|addresses| addresses.typing.clear());
    }

    /// Empties the field, once everyone in it is invited.
    pub(crate) fn clear(self) {
        self.addresses.set(Addresses::default());
        self.picked.set(Vec::new());
    }

    /// Takes in what was pasted as if it were typed after what is there, so a pasted list is split into addresses.
    fn pasted(self, event: &ClipboardEvent) {
        let Some(pasted) = event
            .clipboard_data()
            .and_then(|data| data.get_data("text").ok())
        else {
            return;
        };
        event.prevent_default();
        self.addresses.update(|addresses| {
            let written = format!("{}{pasted}", addresses.typing);
            addresses.typed(&written);
        });
    }

    fn key_pressed(self, event: &KeyboardEvent) {
        match event.key().as_str() {
            "Enter" => {
                event.prevent_default();
                self.addresses.update(Addresses::finish);
            }
            "Backspace" if self.addresses.with(|addresses| addresses.typing.is_empty()) => {
                self.addresses.update(Addresses::remove_last);
            }
            _ => {}
        }
    }
}

/// The field itself: the addresses and people picked as chips, what is being typed,
/// the people suggested for it, and what keeps them from being invited.
pub(crate) fn people_field(
    field: PeopleField,
    id: &'static str,
    label: &'static str,
    hint: Option<&'static str>,
    suggestions: impl Fn() -> Option<AnyView> + Send + Sync + 'static,
) -> impl IntoView {
    html::div().class("field people-field").child((
        html::label()
            .class("label")
            .r#for(id)
            .child(speech::said(label)),
        html::div()
            .class("typing")
            .child((crate::people_field::chips(field, id), suggestions)),
        move || crate::people_field::not_an_address(field),
        move || crate::people_field::too_many(field),
        hint.map(|hint| html::span().class("hint").child(speech::said(hint))),
    ))
}

/// The addresses finished and the people picked, as chips, and after them the address being typed;
/// a click anywhere among them goes on typing.
fn chips(field: PeopleField, id: &'static str) -> impl IntoView {
    let addresses = field.addresses;
    let typed: NodeRef<html::Input> = NodeRef::new();

    html::div()
        .class("addresses")
        .on(ev::click, move |_| {
            if let Some(input) = typed.get_untracked() {
                _ = input.focus();
            }
        })
        .child((
            move || {
                addresses
                    .with(|held| held.finished.clone())
                    .into_iter()
                    .map(|address| crate::people_field::an_address(address, addresses))
                    .collect::<Vec<_>>()
            },
            move || {
                field
                    .picked
                    .get()
                    .into_iter()
                    .map(|picked| crate::people_field::someone_picked(picked, field.picked))
                    .collect::<Vec<_>>()
            },
            html::input()
                .node_ref(typed)
                .id(id)
                .r#type("text")
                .attr("inputmode", "email")
                .attr("autocomplete", "off")
                .prop("value", move || addresses.with(|held| held.typing.clone()))
                .on(ev::input, move |event| {
                    let written = event_target_value(&event);
                    addresses.update(|held| held.typed(&written));
                })
                .on(ev::keydown, move |event| field.key_pressed(&event))
                .on(ev::paste, move |event| field.pasted(&event)),
        ))
}

/// What says the first address finished is none, while one is.
fn not_an_address(field: PeopleField) -> Option<impl IntoView + use<>> {
    field
        .addresses
        .with(Addresses::first_broken)
        .map(|address| {
            let mut told = FluentArgs::new();
            told.set("address", address);
            html::p()
                .class("hint problem")
                .child(speech::say_with("invite-not-an-address", &told))
        })
}

/// What says more are in the field than may be invited at once, while they are.
fn too_many(field: PeopleField) -> Option<impl IntoView + use<>> {
    let picked = field.picked.with(Vec::len);
    let most = field.most.get_value();

    field
        .addresses
        .with(|held| held.too_many(picked, most))
        .then(|| {
            let mut told = FluentArgs::new();
            told.set("max", most);
            html::p()
                .class("hint problem")
                .child(speech::say_with("invite-too-many", &told))
        })
}

/// One address finished, marked where it is none, with a way to remove it.
fn an_address(address: String, addresses: RwSignal<Addresses>) -> impl IntoView {
    let mut told = FluentArgs::new();
    told.set("address", address.clone());
    let removing = address.clone();

    html::span()
        .class("address")
        .class(("broken", !is_an_address(&address)))
        .child((
            html::span().child(address),
            html::button()
                .r#type("button")
                .attr("aria-label", speech::say_with("invite-remove", &told))
                .on(ev::click, move |_| {
                    addresses.update(|held| held.remove(&removing))
                })
                .child("×"),
        ))
}

/// Someone picked, shown by their name and initial, with a way to remove them.
fn someone_picked(picked: Picked, all: RwSignal<Vec<Picked>>) -> impl IntoView {
    let initial = picked
        .name
        .chars()
        .next()
        .map(String::from)
        .unwrap_or_default();
    let removing = picked.id.clone();

    html::span().class("address known-pick").child((
        html::span()
            .class("initial")
            .attr("aria-hidden", "true")
            .child(initial),
        html::span().child(picked.name.clone()),
        html::button()
            .r#type("button")
            .attr(
                "aria-label",
                speech::say_about("invite-remove", "address", &picked.name),
            )
            .on(ev::click, move |_| {
                all.update(|held| held.retain(|each| each.id != removing))
            })
            .child("×"),
    ))
}

/// The people suggested for what is being typed, under a heading; nothing while nobody fits.
pub(crate) fn suggestions(heading: &'static str, suggested: Vec<AnyView>) -> Option<AnyView> {
    if suggested.is_empty() {
        return None;
    }

    Some(
        html::div()
            .class("suggestions")
            .role("group")
            .attr("aria-label", speech::said(heading))
            .child((
                html::span().class("hint").child(speech::said(heading)),
                suggested,
            ))
            .into_any(),
    )
}

/// Someone suggested: their name and what tells them apart, picked by choosing it.
pub(crate) fn a_suggestion(
    name: String,
    facts: String,
    pick: impl Fn() + Send + Sync + 'static,
) -> AnyView {
    html::button()
        .r#type("button")
        .class("suggestion")
        .on(ev::mousedown, |event| event.prevent_default())
        .on(ev::click, move |_| pick())
        .child((
            html::span().class("name").child(name),
            html::span().class("facts").child(facts),
        ))
        .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOST: usize = 20;

    fn typed(written: &str) -> Addresses {
        let mut addresses = Addresses::default();
        addresses.typed(written);

        addresses
    }

    #[test]
    fn an_address_is_finished_once_a_comma_semicolon_space_or_new_line_follows_it() {
        // given: three addresses, ended in each way, and one still being typed
        let addresses = typed("lena@example.org, tomas@example.net;priya@example.org\njonas@exa");

        // expect: the three are finished, the last is still typed
        assert_eq!(
            addresses.finished,
            ["lena@example.org", "tomas@example.net", "priya@example.org"]
        );
        assert_eq!(addresses.typing, "jonas@exa");
    }

    #[test]
    fn an_address_given_twice_is_kept_once_whatever_its_case() {
        // given: lena's address typed twice, once in capitals
        let mut addresses = typed("lena@example.org LENA@Example.org ");

        // when: it is typed a third time and finished
        addresses.typed("lena@example.org");
        addresses.finish();

        // then: it is kept once, and nothing is left being typed
        assert_eq!(addresses.finished, ["lena@example.org"]);
        assert_eq!(addresses.typing, "");
    }

    #[test]
    fn addresses_may_be_invited_only_while_each_is_one_and_there_are_not_too_many() {
        // given: nothing typed yet
        let mut addresses = Addresses::default();
        // expect: there is nobody to invite
        assert!(!addresses.may_be_invited(0, MOST));

        // when: an address is being typed
        addresses.typed("lena@example.org");
        // then: it may be invited before it is finished
        assert!(addresses.may_be_invited(0, MOST));

        // when: something that is no address is finished beside it
        addresses.typed("lena@example.org jonas@example ");
        // then: nothing may be invited, and the broken one is told
        assert!(!addresses.may_be_invited(0, MOST));
        assert_eq!(addresses.first_broken().as_deref(), Some("jonas@example"));

        // when: it is removed, and one address more than allowed is added
        addresses.remove("jonas@example");
        let more: Vec<_> = (0..MOST)
            .map(|n| format!("reader{n}@example.org"))
            .collect();
        addresses.typed(&format!("{} ", more.join(" ")));
        // then: they are too many
        assert!(addresses.too_many(0, MOST));
        assert!(!addresses.may_be_invited(0, MOST));

        // when: the last is removed again
        addresses.remove_last();
        // then: they may be invited
        assert_eq!(addresses.all().len(), MOST);
        assert!(addresses.may_be_invited(0, MOST));
    }

    #[test]
    fn people_picked_count_beside_the_addresses() {
        // given: nothing typed
        let mut addresses = Addresses::default();
        // expect: one person picked is someone to invite
        assert!(addresses.may_be_invited(1, MOST));

        // when: one address short of the most allowed is typed
        let typed: Vec<_> = (1..MOST)
            .map(|n| format!("reader{n}@example.org"))
            .collect();
        addresses.typed(&format!("{} ", typed.join(" ")));
        // then: one person more is still fine, and two are too many
        assert!(addresses.may_be_invited(1, MOST));
        assert!(addresses.too_many(2, MOST));
        assert!(!addresses.may_be_invited(2, MOST));
    }

    #[test]
    fn a_name_fits_where_a_word_of_it_begins_with_what_is_typed() {
        // expect: the start of any word fits, whatever the case
        assert!(name_fits("Marta Grün", "gr"));
        assert!(name_fits("Marta Grün", "MAR"));
        // and: the middle of a word, or nothing typed, does not
        assert!(!name_fits("Marta Grün", "rta"));
        assert!(!name_fits("Marta Grün", "  "));
    }
}
