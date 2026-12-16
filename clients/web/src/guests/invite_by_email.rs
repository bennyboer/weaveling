use email::EmailAddress;
use fluent_bundle::FluentArgs;
use guests_contract::MOST_ADDRESSES_AT_ONCE;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use web_sys::{ClipboardEvent, KeyboardEvent};

use crate::act::{Act, Here};
use crate::guests::known_guests::KnownGuests;
use crate::guests::model::{GuestInvitation, KnownGuest};
use crate::guests::service;
use crate::http::ApiError;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;
use crate::speech::Speech;
use crate::speech::language::Language;

/// The addresses typed so far: those finished, each shown on its own,
/// and the one still being typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Addresses {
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

    /// Finishes the address being typed, as leaving the field or pressing Enter does.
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

    /// Whether these addresses and so many known guests picked beside them are more than may be invited at once.
    fn too_many(&self, known: usize) -> bool {
        self.all().len() + known > MOST_ADDRESSES_AT_ONCE
    }

    /// Whether these addresses may be invited with so many known guests picked beside them:
    /// someone at least, not too many, and each address an email address.
    fn may_be_invited(&self, known: usize) -> bool {
        let all = self.all();

        all.len() + known > 0
            && !self.too_many(known)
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

/// A known guest picked to be invited, by their id and the name they are shown with.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Picked {
    id: String,
    name: String,
}

/// The invitation by email as the dialog holds it: the addresses, the known guests picked and those to pick from,
/// the password asked, if any, and the sending, which hands the links made to whoever opened it.
#[derive(Clone, Copy)]
struct Inviting {
    addresses: RwSignal<Addresses>,
    picked: RwSignal<Vec<Picked>>,
    known: KnownGuests,
    asking_password: RwSignal<bool>,
    password: RwSignal<String>,
    language: RwSignal<Language>,
    sending: Act,
}

impl Inviting {
    fn new(
        copy: ReadingCopyId,
        known: KnownGuests,
        invited: impl Fn(Vec<GuestInvitation>) + Copy + 'static,
        failed: RwSignal<Option<ApiError>>,
    ) -> Self {
        let addresses = RwSignal::new(Addresses::default());
        let picked = RwSignal::new(Vec::<Picked>::new());
        let asking_password = RwSignal::new(false);
        let password = RwSignal::new(String::new());
        let language = RwSignal::new(expect_context::<Speech>().language());
        let copy = StoredValue::new(copy);
        let sending = Act::new(move |(), _: Here| {
            addresses.update(Addresses::finish);
            let emails = addresses.with_untracked(Addresses::all);
            let known = picked.with_untracked(|picked| {
                picked
                    .iter()
                    .map(|each| each.id.clone())
                    .collect::<Vec<_>>()
            });
            let password = asking_password
                .get_untracked()
                .then(|| password.get_untracked());
            let copy = copy.get_value();
            let language = language.get_untracked();
            failed.set(None);

            async move {
                match service::invite_by_email(&copy, emails, known, password, language).await {
                    Ok(made) => invited(made),
                    Err(failure) => _ = failed.try_set(Some(failure)),
                }
            }
        });

        Self {
            addresses,
            picked,
            known,
            asking_password,
            password,
            language,
            sending,
        }
    }

    /// How many are to be invited: the addresses and the known guests picked.
    fn count(self) -> usize {
        self.addresses.with(|addresses| addresses.all().len()) + self.picked.with(Vec::len)
    }

    /// Whether the invitations may be sent: the addresses and known guests picked may be invited,
    /// and the password is given where one is asked.
    fn may_be_sent(self) -> bool {
        let known = self.picked.with(Vec::len);

        self.addresses
            .with(|addresses| addresses.may_be_invited(known))
            && (!self.asking_password.get() || !self.password.with(String::is_empty))
    }

    /// Picks a known guest suggested, in place of what was being typed.
    fn pick(self, guest: &KnownGuest) {
        let name = guest
            .name
            .clone()
            .unwrap_or_else(|| speech::say("joined-former-account"));
        self.picked.update(|picked| {
            picked.push(Picked {
                id: guest.id.clone(),
                name,
            })
        });
        self.addresses.update(|addresses| addresses.typing.clear());
    }

    /// The known guests to suggest for what is being typed.
    fn suggested(self) -> Vec<KnownGuest> {
        let picked = self.picked.with(|picked| {
            picked
                .iter()
                .map(|each| each.id.clone())
                .collect::<Vec<_>>()
        });
        self.addresses
            .with(|addresses| self.known.suggested(&addresses.typing, &picked))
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

/// Inviting guests to a copy by email: their addresses and the known guests picked, a password if one is asked,
/// and the invitations sent, each a link of its own that only its person joins through.
pub fn invite_by_email(
    copy: ReadingCopyId,
    known: KnownGuests,
    invited: impl Fn(Vec<GuestInvitation>) + Copy + 'static,
    cancel: impl Fn() + Copy + Send + Sync + 'static,
    failed: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    let inviting = Inviting::new(copy, known, invited, failed);

    html::div().class("new-link invite-by-email").child((
        addresses_field(inviting),
        language_field(inviting),
        password_field(inviting),
        html::p().class("hint").child(speech::said("invite-until")),
        html::div().class("dialog-actions").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| cancel())
                .child(speech::said("share-cancel")),
            html::button()
                .r#type("button")
                .class("primary")
                .disabled(move || !inviting.may_be_sent())
                .attr("aria-busy", move || inviting.sending.busy())
                .on(ev::click, move |_| inviting.sending.start(()))
                .child(move || {
                    let mut told = FluentArgs::new();
                    told.set("count", inviting.count().max(1));
                    speech::say_with("invite-send", &told)
                }),
        )),
    ))
}

fn addresses_field(inviting: Inviting) -> impl IntoView {
    let addresses = inviting.addresses;

    html::div().class("field").child((
        html::label()
            .class("label")
            .r#for("invite-addresses")
            .child(speech::said("invite-addresses")),
        html::div().class("addresses").child((
            move || {
                addresses
                    .with(|held| held.finished.clone())
                    .into_iter()
                    .map(|address| an_address(address, addresses))
                    .collect::<Vec<_>>()
            },
            move || {
                inviting
                    .picked
                    .get()
                    .into_iter()
                    .map(|picked| a_known_guest_picked(picked, inviting.picked))
                    .collect::<Vec<_>>()
            },
            html::input()
                .id("invite-addresses")
                .r#type("text")
                .attr("inputmode", "email")
                .attr("autocomplete", "off")
                .prop("value", move || addresses.with(|held| held.typing.clone()))
                .on(ev::input, move |event| {
                    let written = event_target_value(&event);
                    addresses.update(|held| held.typed(&written));
                })
                .on(ev::keydown, move |event| inviting.key_pressed(&event))
                .on(ev::paste, move |event| inviting.pasted(&event))
                .on(ev::blur, move |_| addresses.update(Addresses::finish)),
        )),
        move || crate::guests::invite_by_email::suggestions(inviting),
        move || {
            addresses.with(Addresses::first_broken).map(|address| {
                let mut told = FluentArgs::new();
                told.set("address", address);
                html::p()
                    .class("hint problem")
                    .child(speech::say_with("invite-not-an-address", &told))
            })
        },
        move || {
            let known = inviting.picked.with(Vec::len);
            addresses.with(|held| held.too_many(known)).then(|| {
                let mut told = FluentArgs::new();
                told.set("max", MOST_ADDRESSES_AT_ONCE);
                html::p()
                    .class("hint problem")
                    .child(speech::say_with("invite-too-many", &told))
            })
        },
        html::span()
            .class("hint")
            .child(speech::said("invite-addresses-hint")),
    ))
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

/// A known guest picked, shown by their name, with a way to remove them.
fn a_known_guest_picked(picked: Picked, all: RwSignal<Vec<Picked>>) -> impl IntoView {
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

/// The known guests suggested for what is being typed, each picked by choosing it; nothing while nobody fits.
fn suggestions(inviting: Inviting) -> Option<impl IntoView> {
    let suggested = inviting.suggested();
    if suggested.is_empty() {
        return None;
    }

    Some(
        html::div()
            .class("suggestions")
            .role("group")
            .attr("aria-label", speech::said("invite-suggested"))
            .child((
                html::span()
                    .class("hint")
                    .child(speech::said("invite-suggested")),
                suggested
                    .into_iter()
                    .map(|guest| crate::guests::invite_by_email::a_suggestion(guest, inviting))
                    .collect::<Vec<_>>(),
            )),
    )
}

/// One known guest suggested: their name, the copies they joined, and how they are reached.
fn a_suggestion(guest: KnownGuest, inviting: Inviting) -> impl IntoView {
    let name = guest
        .name
        .clone()
        .unwrap_or_else(|| speech::say("joined-former-account"));
    let mut facts: Vec<String> = guest
        .copies
        .iter()
        .map(|copy| speech::say_about("known-copy", "copy", copy))
        .collect();
    match (guest.with_account, &guest.invited_address) {
        (true, _) => facts.push(speech::say("known-with-account")),
        (false, Some(address)) => facts.push(address.clone()),
        (false, None) => {}
    }
    let chosen = StoredValue::new(guest);

    html::button()
        .r#type("button")
        .class("suggestion")
        .on(ev::mousedown, |event| event.prevent_default())
        .on(ev::click, move |_| inviting.pick(&chosen.get_value()))
        .child((
            html::span().class("name").child(name),
            html::span().class("facts").child(facts.join(" · ")),
        ))
}

/// The language the invitations go out in, starting as the one the inviter uses Weaveling in.
fn language_field(inviting: Inviting) -> impl IntoView {
    html::div().class("field").child((
        html::label()
            .class("label")
            .r#for("invite-language")
            .child(speech::said("invite-language")),
        html::select()
            .id("invite-language")
            .on(ev::change, move |event| {
                if let Some(chosen) = Language::told(&event_target_value(&event)) {
                    inviting.language.set(chosen);
                }
            })
            .child(
                Language::EVERY
                    .into_iter()
                    .map(|language| {
                        html::option()
                            .value(language.tag())
                            .prop("selected", move || inviting.language.get() == language)
                            .child(language.own_name())
                    })
                    .collect::<Vec<_>>(),
            ),
        html::span()
            .class("hint")
            .child(speech::said("invite-language-hint")),
        move || {
            inviting.picked.with(|picked| !picked.is_empty()).then(|| {
                html::span()
                    .class("hint")
                    .child(speech::said("invite-known-told"))
            })
        },
    ))
}

fn password_field(inviting: Inviting) -> impl IntoView {
    html::div().class("field").child((
        html::label().class("check").child((
            html::input()
                .r#type("checkbox")
                .prop("checked", move || inviting.asking_password.get())
                .on(ev::change, move |event| {
                    inviting.asking_password.set(event_target_checked(&event))
                }),
            speech::said("links-ask-password"),
        )),
        move || {
            inviting.asking_password.get().then(|| {
                (
                    html::input()
                        .r#type("text")
                        .attr("autocomplete", "off")
                        .attr("aria-label", speech::said("links-password-field"))
                        .prop("value", move || inviting.password.get())
                        .on(ev::input, move |event| {
                            inviting.password.set(event_target_value(&event))
                        }),
                    html::p()
                        .class("password-note")
                        .role("note")
                        .child(speech::said("invite-password-tell")),
                )
            })
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(!addresses.may_be_invited(0));

        // when: an address is being typed
        addresses.typed("lena@example.org");
        // then: it may be invited before it is finished
        assert!(addresses.may_be_invited(0));

        // when: something that is no address is finished beside it
        addresses.typed("lena@example.org jonas@example ");
        // then: nothing may be invited, and the broken one is told
        assert!(!addresses.may_be_invited(0));
        assert_eq!(addresses.first_broken().as_deref(), Some("jonas@example"));

        // when: it is removed, and one address more than allowed is added
        addresses.remove("jonas@example");
        let more: Vec<_> = (0..MOST_ADDRESSES_AT_ONCE)
            .map(|n| format!("reader{n}@example.org"))
            .collect();
        addresses.typed(&format!("{} ", more.join(" ")));
        // then: they are too many
        assert!(addresses.too_many(0));
        assert!(!addresses.may_be_invited(0));

        // when: the last is removed again
        addresses.remove_last();
        // then: they may be invited
        assert_eq!(addresses.all().len(), MOST_ADDRESSES_AT_ONCE);
        assert!(addresses.may_be_invited(0));
    }

    #[test]
    fn known_guests_picked_count_beside_the_addresses() {
        // given: nothing typed
        let mut addresses = Addresses::default();
        // expect: one known guest picked is someone to invite
        assert!(addresses.may_be_invited(1));

        // when: one address short of the most allowed is typed
        let typed: Vec<_> = (1..MOST_ADDRESSES_AT_ONCE)
            .map(|n| format!("reader{n}@example.org"))
            .collect();
        addresses.typed(&format!("{} ", typed.join(" ")));
        // then: one known guest more is still fine, and two are too many
        assert!(addresses.may_be_invited(1));
        assert!(addresses.too_many(2));
        assert!(!addresses.may_be_invited(2));
    }
}
