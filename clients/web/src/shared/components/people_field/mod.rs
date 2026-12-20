/// The addresses typed into a people field so far.
mod addresses;

pub(crate) use addresses::Addresses;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{ClipboardEvent, KeyboardEvent};

use crate::speech;

/// How many people are suggested at once for what is typed.
pub(crate) const SUGGESTED_AT_MOST: usize = 5;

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

    /// Whether what is in the field keeps it from being invited: an address that is none, or too many.
    fn is_refused(self) -> bool {
        let picked = self.picked.with(Vec::len);
        let most = self.most.get_value();

        self.addresses
            .with(|held| held.first_broken().is_some() || held.too_many(picked, most))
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

/// The people field as a form shows it: the field, the id of its input, its label and hint,
/// and the people suggested for what is typed.
pub(crate) struct PeopleFieldOnForm<Suggestions> {
    pub field: PeopleField,
    pub id: &'static str,
    pub label: &'static str,
    pub hint: Option<&'static str>,
    pub suggestions: Suggestions,
}

/// The field itself: the addresses and people picked as chips, what is being typed,
/// the people suggested for it, and what keeps them from being invited.
pub(crate) fn people_field(
    on_form: PeopleFieldOnForm<impl Fn() -> Option<AnyView> + Send + Sync + 'static>,
) -> impl IntoView {
    let PeopleFieldOnForm {
        field,
        id,
        label,
        hint,
        suggestions,
    } = on_form;

    let offering = Offering {
        id,
        shown: RwSignal::new(false),
        list: NodeRef::new(),
        typed: NodeRef::new(),
    };

    html::div().class("field people-field").child((
        html::label()
            .class("label")
            .r#for(id)
            .child(speech::said(label)),
        html::div().class("typing").child((
            crate::shared::components::people_field::chips(field, offering),
            html::div()
                .id(offering.list_id())
                .node_ref(offering.list)
                .on(ev::keydown, move |event| offering.key_pressed(&event))
                .child(move || {
                    let suggested = suggestions();
                    _ = offering.shown.try_set(suggested.is_some());
                    suggested
                }),
        )),
        move || crate::shared::components::people_field::not_an_address(field, id),
        move || crate::shared::components::people_field::too_many(field, id),
        hint.map(|hint| {
            html::span()
                .class("hint")
                .id(format!("{id}-hint"))
                .child(speech::said(hint))
        }),
    ))
}

/// The people suggested under the field, as the field and the keys reach them:
/// down from the field goes to the first, the arrows move between them, and Escape goes back to the field.
#[derive(Clone, Copy)]
struct Offering {
    id: &'static str,
    /// Whether anyone is suggested now.
    shown: RwSignal<bool>,
    list: NodeRef<html::Div>,
    typed: NodeRef<html::Input>,
}

impl Offering {
    fn list_id(self) -> String {
        format!("{}-suggestions", self.id)
    }

    /// What tells of the field: its hint, and what keeps those in it from being invited.
    fn described_by(self) -> String {
        format!("{0}-hint {0}-not-an-address {0}-too-many", self.id)
    }

    fn suggested(self) -> Vec<web_sys::HtmlElement> {
        let Some(found) = self
            .list
            .get_untracked()
            .and_then(|list| list.query_selector_all(".suggestion").ok())
        else {
            return Vec::new();
        };

        (0..found.length())
            .filter_map(|nth| found.get(nth))
            .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
            .collect()
    }

    /// Goes down from the field to the first one suggested, while anyone is.
    fn down_from_the_field(self, event: &KeyboardEvent) {
        if let Some(first) = self.suggested().first() {
            event.prevent_default();
            _ = first.focus();
        }
    }

    fn key_pressed(self, event: &KeyboardEvent) {
        let suggested = self.suggested();
        let active = document().active_element();
        let at = suggested.iter().position(|each| {
            active
                .as_ref()
                .is_some_and(|active| active == each.unchecked_ref::<web_sys::Element>())
        });
        let Some(at) = at else {
            return;
        };
        let going = match event.key().as_str() {
            "ArrowDown" => suggested.get(at + 1),
            "ArrowUp" if at == 0 => {
                self.back_to_the_field(event);
                return;
            }
            "ArrowUp" => suggested.get(at - 1),
            "Escape" => {
                self.back_to_the_field(event);
                return;
            }
            _ => return,
        };
        event.prevent_default();
        if let Some(going) = going {
            _ = going.focus();
        }
    }

    fn back_to_the_field(self, event: &KeyboardEvent) {
        event.prevent_default();
        event.stop_propagation();
        if let Some(typed) = self.typed.get_untracked() {
            _ = typed.focus();
        }
    }
}

/// The addresses finished and the people picked, as chips, and after them the address being typed;
/// a click anywhere among them goes on typing.
fn chips(field: PeopleField, offering: Offering) -> impl IntoView {
    let addresses = field.addresses;
    let typed = offering.typed;
    let id = offering.id;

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
                    .map(|address| {
                        crate::shared::components::people_field::an_address(address, addresses)
                    })
                    .collect::<Vec<_>>()
            },
            move || {
                field
                    .picked
                    .get()
                    .into_iter()
                    .map(|picked| {
                        crate::shared::components::people_field::someone_picked(
                            picked,
                            field.picked,
                        )
                    })
                    .collect::<Vec<_>>()
            },
            html::input()
                .node_ref(typed)
                .id(id)
                .r#type("text")
                .attr("inputmode", "email")
                .attr("autocomplete", "off")
                .attr("aria-describedby", offering.described_by())
                .attr("aria-controls", offering.list_id())
                .attr("aria-expanded", move || offering.shown.get().to_string())
                .attr("aria-invalid", move || field.is_refused().then_some("true"))
                .prop("value", move || addresses.with(|held| held.typing.clone()))
                .on(ev::input, move |event| {
                    let written = event_target_value(&event);
                    addresses.update(|held| held.typed(&written));
                })
                .on(ev::keydown, move |event| {
                    if event.key() == "ArrowDown" {
                        offering.down_from_the_field(&event);
                    } else {
                        field.key_pressed(&event);
                    }
                })
                .on(ev::paste, move |event| field.pasted(&event)),
        ))
}

/// What says the first address finished is none, while one is.
fn not_an_address(field: PeopleField, id: &'static str) -> Option<impl IntoView + use<>> {
    field
        .addresses
        .with(Addresses::first_broken)
        .map(|address| {
            html::p()
                .class("hint problem")
                .id(format!("{id}-not-an-address"))
                .child(speech::say_with(
                    "invite-not-an-address",
                    &[("address", address.into())],
                ))
        })
}

/// What says more are in the field than may be invited at once, while they are.
fn too_many(field: PeopleField, id: &'static str) -> Option<impl IntoView + use<>> {
    let picked = field.picked.with(Vec::len);
    let most = field.most.get_value();

    field
        .addresses
        .with(|held| held.too_many(picked, most))
        .then(|| {
            html::p()
                .class("hint problem")
                .id(format!("{id}-too-many"))
                .child(speech::say_with("invite-too-many", &[("max", most.into())]))
        })
}

/// One address finished, marked where it is none, with a way to remove it.
fn an_address(address: String, addresses: RwSignal<Addresses>) -> impl IntoView {
    let remove = speech::say_with("invite-remove", &[("address", address.as_str().into())]);
    let removing = address.clone();

    html::span()
        .class("address")
        .class(("broken", !addresses::is_an_address(&address)))
        .child((
            html::span().child(address),
            html::button()
                .r#type("button")
                .attr("aria-label", remove)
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
                speech::say_with("invite-remove", &[("address", picked.name.as_str().into())]),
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
