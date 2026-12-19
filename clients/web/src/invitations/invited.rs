use leptos::prelude::*;
use leptos::task;

use crate::accounts::model::AccountId;
use crate::invitations::model::InvitedInto;
use crate::invitations::model::{InvitationId, InvitedPerson, ListedInvitation, Scope, WorkedWith};
use crate::invitations::service;
use crate::members::model::Role;
use crate::shared::components::people_field::PeopleField;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::paged::Paged;
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy;
use crate::shared::networking::working_copy::{Versioned, WorkingCopies};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Intent {
    Withdraw,
}

/// The invitations into an instance or a project, read a page at a time and changed through their working copies,
/// with the form that invites more: the people picked, the role offered and the people the inviter worked with.
#[derive(Clone, Copy)]
pub struct Invited {
    pub(super) into: StoredValue<InvitedInto>,
    pub(super) invitations: WorkingCopies<InvitationId, ListedInvitation, Intent>,
    /// The pages read so far, with the invitations made here since; each change is taken into the working copies.
    pub(super) pages: Paged<ListedInvitation>,
    pub(super) refused: Refused,
    pub(super) people: PeopleField,
    pub(super) worked_with: RwSignal<Vec<WorkedWith>>,
    pub(super) role: RwSignal<Role>,
    pub(super) inviting: Act<Inviting>,
    pub(super) invite_refused: Refused,
}

/// What the form that invites more reads and changes:
/// where it invites into, the invitations held and the pages listing them,
/// the people picked and the role offered, the people worked with, and where a refusal is told.
struct InviteForm {
    into: StoredValue<InvitedInto>,
    invitations: WorkingCopies<InvitationId, ListedInvitation, Intent>,
    pages: Paged<ListedInvitation>,
    people: PeopleField,
    role: RwSignal<Role>,
    worked_with: RwSignal<Vec<WorkedWith>>,
    invite_refused: Refused,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Inviting {
    Typed,
    Again(InvitationId),
}

impl Invited {
    pub(super) fn asked(into: InvitedInto) -> Self {
        let invited = Self::unasked(into);
        invited.load(None);

        invited
    }

    pub fn unasked(into: InvitedInto) -> Self {
        let into = StoredValue::new(into);
        let refused = Refused::new();
        let invitations = WorkingCopies::new(
            move |id: InvitationId, on: ListedInvitation, intent: Intent| async move {
                match intent {
                    Intent::Withdraw => service::withdraw(&id, on.version).await?,
                }

                Ok(on)
            },
            move |id: InvitationId| {
                let into = into.get_value();

                async move { service::listed_invitation(&into, &id).await }
            },
            move |failure| refused.tell(failure),
        );
        let pages = Paged::new();
        let people = PeopleField::new(invitations_contract::MOST_INVITED_AT_ONCE);
        let worked_with = RwSignal::new(Vec::<WorkedWith>::new());
        let role = RwSignal::new(Role::Author);
        let invite_refused = Refused::new();
        let invited = Self {
            into,
            invitations,
            pages,
            refused,
            people,
            worked_with,
            role,
            inviting: Self::inviting(InviteForm {
                into,
                invitations,
                pages,
                people,
                role,
                worked_with,
                invite_refused,
            }),
            invite_refused,
        };
        invited.take_in_each_page();

        invited
    }

    /// Invites the people typed or picked, or one invited before once more.
    /// Those invited are listed first, and offered no longer among the people worked with.
    fn inviting(form: InviteForm) -> Act<Inviting> {
        let InviteForm {
            into,
            invitations,
            pages,
            people,
            role,
            worked_with,
            invite_refused,
        } = form;
        Act::new(move |inviting: Inviting, _: Here| {
            invite_refused.clear();
            let asked = match &inviting {
                Inviting::Typed => Some(Asked {
                    emails: people.emails(),
                    accounts: people
                        .picked_ids()
                        .into_iter()
                        .map(AccountId::from)
                        .collect(),
                    scope: into.with_value(|into| {
                        crate::invitations::invited::scope_of(into, role.get_untracked())
                    }),
                }),
                Inviting::Again(id) => untrack(|| invitations.shown_one(id))
                    .map(|held| crate::invitations::invited::asked_again(&held)),
            };

            async move {
                let Some(asked) = asked else {
                    return;
                };
                let picked = asked.accounts.clone();
                match service::invite(asked.emails, asked.accounts, &asked.scope).await {
                    Ok(made) => {
                        _ = pages
                            .listed
                            .try_update(|listed| _ = listed.splice(0..0, made));
                        _ = worked_with.try_update(|offered| {
                            offered.retain(|each: &WorkedWith| !picked.contains(&each.account))
                        });
                        if inviting == Inviting::Typed {
                            people.clear();
                        }
                    }
                    Err(failed) => invite_refused.tell(failed),
                }
            }
        })
    }

    /// Takes the invitations listed into their working copies whenever a page lands or the list changes here.
    fn take_in_each_page(self) {
        Effect::watch(
            move || self.pages.listed.get(),
            move |listed, _, _| {
                self.invitations.take_in_all(
                    listed
                        .iter()
                        .cloned()
                        .map(crate::invitations::invited::held)
                        .collect(),
                )
            },
            false,
        );
    }

    pub fn load(self, after: Option<String>) {
        let into = self.into.get_value();
        if let (InvitedInto::Project(project), None) = (&into, after.as_ref()) {
            let project = project.clone();
            let worked_with = self.worked_with;
            task::spawn_local(async move {
                if let Ok(offered) = service::worked_with(&project).await {
                    _ = worked_with.try_set(offered);
                }
            });
        }
        let refused = self.refused;
        self.pages.load(
            after,
            move |failed| refused.tell(failed),
            move |after| async move { service::list_invitations(&into, after.as_deref()).await },
        );
    }

    pub(super) fn withdraw(self, id: InvitationId) {
        self.refused.clear();
        let ending = self.invitations.ending(&id, Intent::Withdraw);
        task::spawn_local(async move {
            if ending.await {
                _ = self
                    .pages
                    .listed
                    .try_update(|listed| listed.retain(|held| held.id != id));
            }
        });
    }

    pub(super) fn offer_as(self, role: Role) {
        self.role.set(role);
    }
}

impl Versioned for ListedInvitation {
    fn version(&self) -> u64 {
        self.version
    }
}

impl working_copy::Intent<ListedInvitation> for Intent {
    fn lay_over(&self, _: &mut ListedInvitation) {}

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        (self == earlier).then(|| self.clone())
    }
}

/// Whom to invite at once, and into what.
struct Asked {
    emails: Vec<String>,
    accounts: Vec<AccountId>,
    scope: Scope,
}

fn held(invitation: ListedInvitation) -> (InvitationId, ListedInvitation) {
    (invitation.id.clone(), invitation)
}

/// Whom to invite again, and into what, for an invitation made before.
fn asked_again(held: &ListedInvitation) -> Asked {
    match &held.to {
        InvitedPerson::Address(email) => Asked {
            emails: vec![email.clone()],
            accounts: Vec::new(),
            scope: held.scope.clone(),
        },
        InvitedPerson::Account { id, .. } => Asked {
            emails: Vec::new(),
            accounts: vec![id.clone()],
            scope: held.scope.clone(),
        },
    }
}

fn scope_of(into: &InvitedInto, role: Role) -> Scope {
    match into {
        InvitedInto::Instance => Scope::Instance,
        InvitedInto::Project(project) => Scope::Project {
            project: project.clone(),
            role,
        },
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::invitations::model::Status;
    use crate::shared::networking::working_copy::Intent as _;

    fn an_open_invitation() -> ListedInvitation {
        held(ListedInvitation {
            id: InvitationId::from("invitation_1".to_owned()),
            version: 1,
            to: InvitedPerson::Address("grace@example.com".to_owned()),
            issued_at: datetime!(2026-10-23 08:00 UTC),
            until: datetime!(2026-10-30 08:00 UTC),
            status: Status::Open,
            scope: Scope::Instance,
        })
        .1
    }

    #[test]
    fn a_withdrawal_on_its_way_changes_nothing_shown() {
        // given: an open invitation
        let open = an_open_invitation();

        // when: its withdrawal is laid over it
        let mut shown = open.clone();
        Intent::Withdraw.lay_over(&mut shown);

        // then: it shows as it was
        assert_eq!(shown, open);
    }

    #[test]
    fn a_second_withdrawal_waiting_is_sent_as_one() {
        // expect: two withdrawals in a row merge into one
        assert_eq!(
            Intent::Withdraw.merged_after(&Intent::Withdraw),
            Some(Intent::Withdraw)
        );
    }

    #[test]
    fn an_address_is_invited_again_by_its_address_into_the_same_scope() {
        // given:
        let expired = ListedInvitation {
            status: Status::Expired,
            ..an_open_invitation()
        };

        // when:
        let asked = crate::invitations::invited::asked_again(&expired);

        // then:
        assert_eq!(asked.emails, vec!["grace@example.com".to_owned()]);
        // and:
        assert!(asked.accounts.is_empty());
        // and:
        assert_eq!(asked.scope, Scope::Instance);
    }

    #[test]
    fn an_account_is_invited_again_as_that_account() {
        // given:
        let expired = ListedInvitation {
            to: InvitedPerson::Account {
                id: AccountId::from("account_ada".to_owned()),
                name: Some("Ada".to_owned()),
            },
            status: Status::Expired,
            ..an_open_invitation()
        };

        // when:
        let asked = crate::invitations::invited::asked_again(&expired);

        // then:
        assert!(asked.emails.is_empty());
        // and:
        assert_eq!(
            asked.accounts,
            vec![AccountId::from("account_ada".to_owned())]
        );
    }

    #[test]
    fn an_invitation_into_a_project_carries_the_role_offered() {
        // when:
        let scope = crate::invitations::invited::scope_of(
            &InvitedInto::Project("project_1".to_owned()),
            Role::Reader,
        );

        // then:
        assert_eq!(
            scope,
            Scope::Project {
                project: "project_1".to_owned(),
                role: Role::Reader,
            }
        );
    }
}
