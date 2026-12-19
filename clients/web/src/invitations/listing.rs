use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::model::AccountId;
use crate::invitations::invited::{Invited, Inviting};
use crate::invitations::model::InvitedInto;
use crate::invitations::model::{
    DeclineReason, InvitedPerson, ListedInvitation, Scope, Status, WorkedWith,
};
use crate::members::model::Role;
use crate::shared::browser::moment;
use crate::shared::components::avatar;
use crate::shared::components::blocks;
use crate::shared::components::blocks::{ListCard, Row};
use crate::shared::components::people_field::PeopleFieldOnForm;
use crate::speech;

/// The invitations as a list card, with the form to invite someone at its top.
/// An instance's invitations are headed "Invitations", a project's "Invited".
pub fn invitations_listing(into: InvitedInto) -> impl IntoView {
    let heading = match into {
        InvitedInto::Instance => "instance-invitations-heading",
        InvitedInto::Project(_) => "members-invited",
    };
    let invited = Invited::asked(into);

    blocks::list_card(ListCard {
        style_class: "invitations",
        heading: speech::said(heading),
        tools: (),
        body: (
            html::div().class("inviting").child(invited.form()),
            invited.list(),
        ),
        foot: (),
    })
}

impl Invited {
    fn into_a_project(self) -> bool {
        self.into
            .with_value(|into| matches!(into, InvitedInto::Project(_)))
    }

    /// The form that invites, and why inviting was refused, if it was.
    pub fn form(self) -> impl IntoView {
        (self.inviting_form(), self.invite_refused.shown())
    }

    /// The invitations listed, a page at a time, or a hint where there are none.
    pub fn list(self) -> impl IntoView {
        (
            self.refused.shown(),
            move || {
                (self.invitations.is_read() && self.invitations.shown().is_empty()).then(|| {
                    html::p()
                        .class("hint")
                        .child(speech::said("instance-invitations-none"))
                })
            },
            html::div()
                .class("invitations")
                .child(blocks::rows(move || {
                    self.invitations
                        .shown()
                        .into_iter()
                        .map(|invitation| self.listed(invitation))
                        .collect_view()
                })),
            move || {
                self.pages.next.get().map(|next| {
                    blocks::more(
                        "instance-invitations-more",
                        move || self.pages.loading.get(),
                        move |_| self.load(Some(next.clone())),
                    )
                })
            },
        )
    }

    fn inviting_form(self) -> impl IntoView {
        let into_a_project = self.into_a_project();

        html::form()
            .class("invite")
            .on(ev::submit, move |event| {
                event.prevent_default();
                self.inviting.start(Inviting::Typed);
            })
            .child((
                self.people_invited(),
                into_a_project.then(|| self.role_offered()),
                html::button()
                    .r#type("submit")
                    .class("primary")
                    .disabled(move || !self.people.may_be_invited())
                    .attr("aria-busy", move || self.inviting.busy_on(&Inviting::Typed))
                    .child(speech::said("instance-invite-confirm")),
                html::p()
                    .class("hint invite-hint")
                    .child(speech::said(if into_a_project {
                        "members-invite-people-hint"
                    } else {
                        "instance-invite-emails-hint"
                    })),
            ))
    }

    /// The field for whom to invite: people or addresses into a project, addresses into the instance.
    fn people_invited(self) -> AnyView {
        match self.into_a_project() {
            true => crate::shared::components::people_field::people_field(PeopleFieldOnForm {
                field: self.people,
                id: "invite-people",
                label: "members-invite-people",
                hint: None,
                suggestions: move || self.suggestions(),
            })
            .into_any(),
            false => crate::shared::components::people_field::people_field(PeopleFieldOnForm {
                field: self.people,
                id: "invite-instance",
                label: "instance-invite-emails",
                hint: None,
                suggestions: || None,
            })
            .into_any(),
        }
    }

    fn role_offered(self) -> impl IntoView {
        let role = self.role;

        html::label().class("field as").child((
            html::span().child(speech::said("members-invite-as")),
            html::select()
                .on(ev::change, move |event| {
                    if let Some(chosen) = Role::of(&event_target_value(&event)) {
                        self.offer_as(chosen);
                    }
                })
                .child(
                    Role::ALL
                        .into_iter()
                        .map(|offered| {
                            html::option()
                                .value(offered.named())
                                .prop("selected", move || role.get() == offered)
                                .child(speech::said(offered.message()))
                        })
                        .collect::<Vec<_>>(),
                ),
        ))
    }

    /// The people the inviter works with whose name fits what is typed, each picked by choosing it,
    /// with the projects the two share; none already picked.
    fn suggestions(self) -> Option<AnyView> {
        let typed = self.people.typing();
        let picked: Vec<AccountId> = untrack(|| self.people.picked_ids())
            .into_iter()
            .map(AccountId::from)
            .collect();
        let suggested = self
            .worked_with
            .with(|offered| crate::invitations::listing::suggested(offered, &picked, &typed));

        crate::shared::components::people_field::suggestions(
            "members-worked-with",
            suggested
                .into_iter()
                .map(|offered| {
                    let facts = speech::say_with(
                        "members-worked-with-in",
                        &[("projects", offered.projects.join(", ").into())],
                    );
                    let picked = StoredValue::new((offered.account, offered.name.clone()));

                    crate::shared::components::people_field::a_suggestion(
                        offered.name,
                        facts,
                        move || {
                            let (id, name) = picked.get_value();
                            self.people.pick(id.to_string(), name)
                        },
                    )
                })
                .collect(),
        )
    }

    fn listed(self, invitation: ListedInvitation) -> impl IntoView {
        let issued = speech::say_with(
            "instance-invitation-issued",
            &[("when", moment::human_time(invitation.issued_at).into())],
        );
        let (seed, shown, by_notice) = match &invitation.to {
            InvitedPerson::Address(email) => (email.clone(), email.clone(), false),
            InvitedPerson::Account { id, name } => (
                id.to_string(),
                name.clone()
                    .unwrap_or_else(|| speech::say("joined-former-account")),
                true,
            ),
        };

        blocks::row(Row {
            leading: avatar::avatar(&seed, Some(&shown), None),
            name: shown,
            detail: issued,
            marks: (
                by_notice.then(|| {
                    html::span()
                        .class("mark")
                        .child(speech::said("links-told-by-notice"))
                }),
                crate::invitations::listing::status_mark(&invitation),
                match &invitation.scope {
                    Scope::Instance => None,
                    Scope::Project { role, .. } => Some(
                        html::span()
                            .class("mark")
                            .child(speech::said(role.message())),
                    ),
                },
            ),
            actions: self.invitation_actions(&invitation),
        })
    }

    /// What may be done to an invitation: inviting again once it expired, withdrawing it while it is open.
    fn invitation_actions(self, invitation: &ListedInvitation) -> impl IntoView + use<> {
        let id = StoredValue::new(invitation.id.clone());
        let again = StoredValue::new(Inviting::Again(invitation.id.clone()));

        (
            (invitation.status == Status::Expired).then(|| {
                html::button()
                    .r#type("button")
                    .attr("aria-busy", move || {
                        again.with_value(|again| self.inviting.busy_on(again))
                    })
                    .on(ev::click, move |_| self.inviting.start(again.get_value()))
                    .child(speech::said("instance-invitation-invite-again"))
            }),
            (invitation.status == Status::Open).then(|| {
                html::button()
                    .r#type("button")
                    .attr("aria-busy", move || {
                        id.with_value(|id| self.invitations.unanswered_on(id))
                            .then_some("true")
                    })
                    .on(ev::click, move |_| self.withdraw(id.get_value()))
                    .child(speech::said("instance-invitation-withdraw"))
            }),
        )
    }
}

/// The people worked with whose name fits what is typed, at most as many as are suggested, none already picked.
fn suggested(offered: &[WorkedWith], picked: &[AccountId], typed: &str) -> Vec<WorkedWith> {
    offered
        .iter()
        .filter(|each| !picked.contains(&each.account))
        .filter(|each| crate::shared::components::people_field::name_fits(&each.name, typed))
        .take(crate::shared::components::people_field::SUGGESTED_AT_MOST)
        .cloned()
        .collect()
}

/// The mark that says where an invitation stands: open or expired until when, or declined and why.
fn status_mark(invitation: &ListedInvitation) -> impl IntoView + use<> {
    let until = moment::human_time(invitation.until);
    let (mark, told) = match invitation.status {
        Status::Open => (
            "mark",
            speech::say_with(
                "instance-invitation-open",
                &[("when", until.as_str().into())],
            ),
        ),
        Status::Expired => (
            "mark expired",
            speech::say_with(
                "instance-invitation-expired",
                &[("when", until.as_str().into())],
            ),
        ),
        Status::Declined(DeclineReason::AddressHasAccount) => (
            "mark declined",
            speech::say("instance-invitation-declined-address-has-account"),
        ),
        Status::Declined(DeclineReason::TurnedDown) => (
            "mark declined",
            speech::say("instance-invitation-declined-turned-down"),
        ),
    };

    html::span().class(mark).child(told)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worked_with(account: &str, name: &str) -> WorkedWith {
        WorkedWith {
            account: AccountId::from(account.to_owned()),
            name: name.to_owned(),
            projects: vec!["Book".to_owned()],
        }
    }

    #[test]
    fn only_people_whose_name_fits_and_who_are_not_picked_are_suggested() {
        // given:
        let offered = [
            worked_with("account_ada", "Ada Lovelace"),
            worked_with("account_alan", "Alan Turing"),
            worked_with("account_grace", "Grace Hopper"),
        ];
        let picked = [AccountId::from("account_alan".to_owned())];

        // when:
        let suggested = crate::invitations::listing::suggested(&offered, &picked, "a");

        // then:
        assert_eq!(suggested, vec![worked_with("account_ada", "Ada Lovelace")]);
    }

    #[test]
    fn nobody_is_suggested_while_nothing_is_typed() {
        // given:
        let offered = [worked_with("account_ada", "Ada Lovelace")];

        // expect:
        assert!(crate::invitations::listing::suggested(&offered, &[], " ").is_empty());
    }
}
