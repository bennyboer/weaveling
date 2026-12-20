use guests_contract::MOST_PEOPLE_AT_ONCE;
use leptos::prelude::*;
use leptos::{IntoView, html, task};

use crate::guests::model::{KnownGuest, KnownGuestId};
use crate::guests::service as guests;
use crate::guests::service::EmailInvitations;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::components::option_cards::OptionCard;
use crate::shared::components::people_field::PeopleField;
use crate::shared::components::people_field::PeopleFieldOnForm;
use crate::speech;
use crate::speech::Speech;
use crate::speech::language::Language;

/// Whom a reading copy is shared with as it is made: whether it is shared with readers now at all,
/// or only made, for the authors to leave remarks first; the addresses typed and known guests picked;
/// and the language the invitations go out in. Where the instance mails nobody, only known guests
/// with an account may be picked, as a notice reaches them; no address is invited.
#[derive(Clone, Copy)]
pub(crate) struct Whom {
    shared_now: RwSignal<bool>,
    people: PeopleField,
    known: RwSignal<Vec<KnownGuest>>,
    language: RwSignal<Language>,
    mails: RwSignal<bool>,
}

/// Whom to invite, as it stood when the copy was asked to be made.
pub(crate) struct Asked {
    emails: Vec<String>,
    known: Vec<KnownGuestId>,
    language: Language,
}

impl Whom {
    /// Asks whether the instance mails guests, and for the known guests of the project.
    pub(crate) fn of(project: String) -> Self {
        let whom = Self {
            shared_now: RwSignal::new(true),
            people: PeopleField::new(MOST_PEOPLE_AT_ONCE),
            known: RwSignal::new(Vec::new()),
            language: RwSignal::new(expect_context::<Speech>().language()),
            mails: RwSignal::new(false),
        };
        task::spawn_local(async move {
            if let Ok(mails) = guests::mails_guests().await {
                _ = whom.mails.try_set(mails);
            }
            if let Ok(known) = guests::known_guests_in_project(&project).await {
                _ = whom.known.try_set(known);
            }
        });

        whom
    }

    /// Whether anyone could be invited at all: anyone where the instance mails,
    /// otherwise only known guests with an account.
    fn may_reach_anyone(self) -> bool {
        self.mails.get()
            || self
                .known
                .with(|known| known.iter().any(|guest| guest.with_account))
    }

    /// Whether the copy is shared with readers as it is made: as chosen, and where anyone could be invited.
    pub(crate) fn shares_now(self) -> bool {
        self.shared_now.get() && self.may_reach_anyone()
    }

    /// How many are to be invited: none where the copy is only made; everyone named,
    /// or where the instance mails nobody, those picked.
    pub(crate) fn count(self) -> usize {
        if !self.shares_now() {
            0
        } else if self.mails.get() {
            self.people.count()
        } else {
            self.people.picked_ids_tracked().len()
        }
    }

    /// Whether the copy may be made as chosen: only made, or shared with someone named who may be invited,
    /// and no address where the instance mails nobody.
    pub(crate) fn may_be_invited(self) -> bool {
        if !self.shares_now() {
            true
        } else if self.mails.get() {
            self.count() > 0 && self.people.may_be_invited()
        } else {
            self.count() > 0 && !self.people.has_addresses()
        }
    }

    /// Whom to invite, if anyone, the address being typed finished first;
    /// where the instance mails nobody, only those picked; nobody where the copy is only made.
    pub(crate) fn asked(self) -> Option<Asked> {
        if !untrack(|| self.shares_now()) {
            return None;
        }
        let mails = self.mails.get_untracked();
        let asked = Asked {
            emails: if mails {
                self.people.emails()
            } else {
                Vec::new()
            },
            known: self
                .people
                .picked_ids()
                .into_iter()
                .map(KnownGuestId::from)
                .collect(),
            language: self.language.get_untracked(),
        };

        (!asked.emails.is_empty() || !asked.known.is_empty()).then_some(asked)
    }

    /// What happens once the copy is made, a card each: shared with readers now, the field to name them in
    /// below it, or only made, for the authors to leave remarks first. Where nobody could be invited,
    /// the first is greyed out and says why, and only making it stands chosen.
    pub(crate) fn choice(self) -> impl IntoView {
        let option = move |now: bool, named: &'static str, hint: Signal<String>| {
            crate::shared::components::option_cards::option_card(OptionCard {
                group: "share-then",
                chosen: Signal::derive(move || self.shares_now() == now),
                unavailable: Signal::derive(move || now && !self.may_reach_anyone()),
                choose: move || self.shared_now.set(now),
                named: speech::said(named),
                hint,
            })
        };
        let now_hint = Signal::derive(move || {
            speech::say(if !self.may_reach_anyone() {
                "share-now-unreachable"
            } else if self.mails.get() {
                "share-now-hint"
            } else {
                "share-now-hint-no-mail"
            })
        });

        html::fieldset().class("what option-cards").child((
            html::legend()
                .class("label")
                .child(speech::said("share-then")),
            option(true, "share-now", now_hint),
            move || {
                self.shares_now()
                    .then(|| crate::shared::components::option_cards::within(self.field()))
            },
            option(
                false,
                "share-only-make",
                Signal::derive(speech::said("share-only-make-hint")),
            ),
        ))
    }

    /// The field to name them in, with the language once an address is typed.
    /// Where the instance mails nobody, the field offers known guests with an account only,
    /// and tells that no address can be invited.
    fn field(self) -> impl IntoView {
        move || {
            if !self.mails.get() {
                return (
                    crate::shared::components::people_field::people_field(PeopleFieldOnForm {
                        field: self.people,
                        id: "share-invite-addresses",
                        label: "share-known-accounts",
                        hint: None,
                        suggestions: move || self.suggested(),
                    }),
                    move || {
                        self.people.has_addresses().then(|| {
                            html::p()
                                .class("hint problem")
                                .child(speech::said("share-no-mail-addresses"))
                        })
                    },
                )
                    .into_any();
            }

            (
                crate::shared::components::people_field::people_field(PeopleFieldOnForm {
                    field: self.people,
                    id: "share-invite-addresses",
                    label: "invite-addresses",
                    hint: None,
                    suggestions: move || self.suggested(),
                }),
                move || {
                    self.people.has_addresses().then(|| {
                        crate::guests::invite_by_email::language_field(self.language, self.people)
                    })
                },
            )
                .into_any()
        }
    }

    fn suggested(self) -> Option<AnyView> {
        let picked = untrack(|| self.people.picked_ids());
        let mails = self.mails.get();
        let suggested = self.known.with(|known| {
            let reached: Vec<KnownGuest> = known
                .iter()
                .filter(|guest| mails || guest.with_account)
                .cloned()
                .collect();

            crate::guests::known_guests::suggested_among(&reached, &self.people.typing(), &picked)
        });

        crate::shared::components::people_field::suggestions(
            "invite-suggested",
            suggested
                .into_iter()
                .map(|guest| crate::guests::invite_by_email::a_suggestion(guest, self.people))
                .collect(),
        )
    }
}

/// Invites whoever was asked for into the copy just made, and tells how it went, for a quiet note.
/// It counts the people asked for, as the guests may invite them only once they hear of the copy.
pub(crate) async fn invited_into(copy: &ReadingCopyId, asked: Asked) -> String {
    let count = asked.emails.len() + asked.known.len();
    let invitations = EmailInvitations {
        reading_copy: copy.clone(),
        emails: asked.emails,
        known: asked.known,
        password: None,
        language: asked.language,
    };
    match guests::invite_by_email(invitations).await {
        Ok(_) => speech::say_with("share-made-invited", &[("count", count.into())]),
        Err(_) => speech::say("share-made-not-invited"),
    }
}
