use guests_contract::MOST_PEOPLE_AT_ONCE;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::guests::known_guests::KnownGuests;
use crate::guests::model::{GuestInvitation, KnownGuest, KnownGuestId};
use crate::guests::service;
use crate::guests::service::EmailInvitations;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::components::dialog;
use crate::shared::components::people_field::PeopleField;
use crate::shared::components::people_field::PeopleFieldOnForm;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;
use crate::speech::Speech;
use crate::speech::language::Language;

/// The invitation by email as the dialog holds it: the addresses, the known guests picked and those to pick from,
/// the password asked, if any, and the sending, which hands the links made to whoever opened it.
#[derive(Clone, Copy)]
struct Inviting {
    people: PeopleField,
    known: KnownGuests,
    asking_password: RwSignal<bool>,
    password: RwSignal<String>,
    language: RwSignal<Language>,
    sending: Act,
}

impl Inviting {
    fn to(
        copy: ReadingCopyId,
        known: KnownGuests,
        invited: impl Fn(Vec<GuestInvitation>) + Copy + 'static,
        failed: Refused,
    ) -> Self {
        let people = PeopleField::new(MOST_PEOPLE_AT_ONCE);
        let asking_password = RwSignal::new(false);
        let password = RwSignal::new(String::new());
        let language = RwSignal::new(expect_context::<Speech>().language());
        let copy = StoredValue::new(copy);
        let sending = Act::new(move |(), _: Here| {
            let emails = people.emails();
            let known = people
                .picked_ids()
                .into_iter()
                .map(KnownGuestId::from)
                .collect();
            let password = asking_password
                .get_untracked()
                .then(|| password.get_untracked());
            let copy = copy.get_value();
            let language = language.get_untracked();
            failed.clear();

            async move {
                let invitations = EmailInvitations {
                    reading_copy: copy,
                    emails,
                    known,
                    password,
                    language,
                };
                match service::invite_by_email(invitations).await {
                    Ok(made) => invited(made),
                    Err(failure) => failed.tell(failure),
                }
            }
        });

        Self {
            people,
            known,
            asking_password,
            password,
            language,
            sending,
        }
    }

    /// Whether the invitations may be sent: whoever is in the field may be invited,
    /// and the password is given where one is asked.
    fn may_be_sent(self) -> bool {
        self.people.may_be_invited()
            && (!self.asking_password.get() || !self.password.with(String::is_empty))
    }

    /// The known guests to suggest for what is being typed, each picked by choosing it.
    fn suggested(self) -> Option<AnyView> {
        let picked = untrack(|| self.people.picked_ids());
        let suggested = self.known.suggested(&self.people.typing(), &picked);

        crate::shared::components::people_field::suggestions(
            "invite-suggested",
            suggested
                .into_iter()
                .map(|guest| crate::guests::invite_by_email::a_suggestion(guest, self.people))
                .collect(),
        )
    }
}

/// What inviting by email is opened with: the reading copy, the known guests to pick from,
/// what is done with the links once made, how it is left without sending, and where a failure is told.
pub struct ByEmail {
    pub reading_copy: ReadingCopyId,
    pub known: KnownGuests,
    pub invited: Callback<Vec<GuestInvitation>>,
    pub cancel: Callback<()>,
    pub failed: Refused,
}

/// Inviting guests to a copy by email: their addresses and the known guests picked, a password if one is asked,
/// and the invitations sent, each a link of its own that only its person joins through.
pub fn invite_by_email(by_email: ByEmail) -> impl IntoView {
    let (invited, cancel) = (by_email.invited, by_email.cancel);

    Inviting::to(
        by_email.reading_copy,
        by_email.known,
        move |made| invited.run(made),
        by_email.failed,
    )
    .view(move || cancel.run(()))
}

impl Inviting {
    fn view(self, cancel: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
        let inviting = self;

        html::div().class("new-link invite-by-email").child((
            crate::shared::components::people_field::people_field(PeopleFieldOnForm {
                field: inviting.people,
                id: "invite-addresses",
                label: "invite-addresses",
                hint: Some("invite-addresses-hint"),
                suggestions: move || inviting.suggested(),
            }),
            language_field(inviting.language, inviting.people),
            crate::guests::invite_by_email::password_field(inviting),
            html::p().class("hint").child(speech::said("invite-until")),
            dialog::actions(
                cancel,
                html::button()
                    .r#type("button")
                    .class("primary")
                    .disabled(move || !inviting.may_be_sent())
                    .attr("aria-busy", move || inviting.sending.busy())
                    .on(ev::click, move |_| inviting.sending.start(()))
                    .child(move || {
                        speech::say_with(
                            "invite-send",
                            &[("count", inviting.people.count().max(1).into())],
                        )
                    }),
            ),
        ))
    }
}

/// One known guest suggested: their name, the copies they joined, and how they are reached.
pub(crate) fn a_suggestion(guest: KnownGuest, people: PeopleField) -> AnyView {
    let name = guest
        .name
        .clone()
        .unwrap_or_else(|| speech::say("joined-former-account"));
    let mut facts: Vec<String> = guest
        .copies
        .iter()
        .map(|copy| speech::say_with("known-copy", &[("copy", copy.as_str().into())]))
        .collect();
    match (guest.with_account, &guest.invited_address) {
        (true, _) => facts.push(speech::say("known-with-account")),
        (false, Some(address)) => facts.push(address.clone()),
        (false, None) => {}
    }
    let id = StoredValue::new(guest.id.as_str().to_owned());
    let picked = StoredValue::new(name.clone());

    crate::shared::components::people_field::a_suggestion(name, facts.join(" · "), move || {
        people.pick(id.get_value(), picked.get_value())
    })
}

/// The language the invitations go out in, starting as the one the inviter uses Weaveling in.
pub(crate) fn language_field(language: RwSignal<Language>, people: PeopleField) -> impl IntoView {
    html::div().class("field").child((
        html::label()
            .class("label")
            .r#for("invite-language")
            .child(speech::said("invite-language")),
        html::select()
            .id("invite-language")
            .attr(
                "aria-describedby",
                "invite-language-hint invite-language-known",
            )
            .on(ev::change, move |event| {
                if let Some(chosen) = Language::from_tag(&event_target_value(&event)) {
                    language.set(chosen);
                }
            })
            .child(
                Language::EVERY
                    .into_iter()
                    .map(|each| {
                        html::option()
                            .value(each.tag())
                            .prop("selected", move || language.get() == each)
                            .child(each.own_name())
                    })
                    .collect::<Vec<_>>(),
            ),
        html::span()
            .class("hint")
            .id("invite-language-hint")
            .child(speech::said("invite-language-hint")),
        move || {
            people.has_picked().then(|| {
                html::span()
                    .class("hint")
                    .id("invite-language-known")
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
