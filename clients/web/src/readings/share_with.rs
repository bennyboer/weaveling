use fluent_bundle::FluentArgs;
use guests_contract::MOST_PEOPLE_AT_ONCE;
use leptos::prelude::*;
use leptos::{IntoView, html, task};

use crate::guests::model::KnownGuest;
use crate::guests::service as guests;
use crate::people_field::PeopleField;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;
use crate::speech::Speech;
use crate::speech::language::Language;

/// Whom a reading copy is shared with as it is made: addresses typed and known guests picked,
/// and the language the invitations go out in. Where the instance mails nobody, only known guests
/// with an account may be picked, as a notice reaches them; no address is invited.
#[derive(Clone, Copy)]
pub(crate) struct Whom {
    people: PeopleField,
    known: RwSignal<Vec<KnownGuest>>,
    language: RwSignal<Language>,
    mails: RwSignal<bool>,
}

/// Whom to invite, as it stood when the copy was asked to be made.
pub(crate) struct Asked {
    emails: Vec<String>,
    known: Vec<String>,
    language: Language,
}

impl Whom {
    /// Asks whether the instance mails guests, and for the known guests of the project.
    pub(crate) fn of(project: String) -> Self {
        let whom = Self {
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

    /// How many are to be invited: everyone named, or where the instance mails nobody, those picked.
    pub(crate) fn count(self) -> usize {
        if self.mails.get() {
            self.people.count()
        } else {
            self.people.picked_ids_tracked().len()
        }
    }

    /// Whether whoever is named may be invited: anyone may, as nobody may,
    /// but no address where the instance mails nobody.
    pub(crate) fn may_be_invited(self) -> bool {
        if self.mails.get() {
            self.count() == 0 || self.people.may_be_invited()
        } else {
            !self.people.has_addresses()
        }
    }

    /// Whom to invite, if anyone, the address being typed finished first;
    /// where the instance mails nobody, only those picked.
    pub(crate) fn asked(self) -> Option<Asked> {
        let mails = self.mails.get_untracked();
        let asked = Asked {
            emails: if mails {
                self.people.emails()
            } else {
                Vec::new()
            },
            known: self.people.picked_ids(),
            language: self.language.get_untracked(),
        };

        (!asked.emails.is_empty() || !asked.known.is_empty()).then_some(asked)
    }

    /// The field to name them in, with the language once an address is typed.
    /// Where the instance mails nobody, the field offers known guests with an account, if there are any,
    /// and tells that no address can be invited; with none, only how the copy is shared once made.
    pub(crate) fn field(self) -> impl IntoView {
        move || {
            if !self.mails.get() {
                if !self
                    .known
                    .with(|known| known.iter().any(|guest| guest.with_account))
                {
                    return html::p()
                        .class("hint")
                        .child(speech::said("share-later"))
                        .into_any();
                }

                return (
                    crate::people_field::people_field(
                        self.people,
                        "share-invite-addresses",
                        "share-known-accounts",
                        Some("share-who-hint-no-mail"),
                        move || self.suggested(),
                    ),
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
                crate::people_field::people_field(
                    self.people,
                    "share-invite-addresses",
                    "invite-addresses",
                    Some("share-who-hint"),
                    move || self.suggested(),
                ),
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

        crate::people_field::suggestions(
            "invite-suggested",
            suggested
                .into_iter()
                .map(|guest| crate::guests::invite_by_email::a_suggestion(guest, self.people))
                .collect(),
        )
    }
}

/// Invites whoever was asked for into the copy just made, and tells how it went, for a quiet note.
pub(crate) async fn invited_into(copy: &ReadingCopyId, asked: Asked) -> String {
    match guests::invite_by_email(copy, asked.emails, asked.known, None, asked.language).await {
        Ok(made) => {
            let mut told = FluentArgs::new();
            told.set("count", made.len());

            speech::say_with("share-made-invited", &told)
        }
        Err(_) => speech::say("share-made-not-invited"),
    }
}
