use leptos::prelude::*;
use leptos::task;

use crate::act::{Act, Here};
use crate::http::ApiError;
use crate::invitations::listed::{InvitedPerson, ListedInvitation, Scope, WorkedWith};
use crate::invitations::service;
use crate::invitations::service::InvitedInto;
use crate::members::listed::Role;
use crate::people_field::PeopleField;
use crate::working_copy;
use crate::working_copy::{Versioned, WorkingCopies};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Intent {
    Withdraw,
}

#[derive(Clone, Copy)]
pub struct Invited {
    pub(super) into: StoredValue<InvitedInto>,
    pub(super) invitations: WorkingCopies<String, ListedInvitation, Intent>,
    pub(super) next: RwSignal<Option<String>>,
    pub(super) loading: RwSignal<bool>,
    pub(super) refused: RwSignal<Option<ApiError>>,
    pub(super) people: PeopleField,
    pub(super) worked_with: RwSignal<Vec<WorkedWith>>,
    pub(super) role: RwSignal<Role>,
    pub(super) inviting: Act<Inviting>,
    pub(super) invite_refused: RwSignal<Option<ApiError>>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Inviting {
    Typed,
    Again(String),
}

impl Invited {
    pub(super) fn asked(into: InvitedInto) -> Self {
        let invited = Self::unasked(into);
        invited.load(None);

        invited
    }

    pub fn unasked(into: InvitedInto) -> Self {
        let into = StoredValue::new(into);
        let refused = RwSignal::new(None);
        let invitations = WorkingCopies::new(
            move |id: String, on: ListedInvitation, intent: Intent| async move {
                match intent {
                    Intent::Withdraw => service::withdraw(&id, on.version).await?,
                }

                Ok(on)
            },
            move |id: String| {
                let into = into.get_value();

                async move { service::listed_invitation(&into, &id).await }
            },
            move |failure| _ = refused.try_set(Some(failure)),
        );
        let people = PeopleField::new(invitations_contract::MOST_INVITED_AT_ONCE);
        let worked_with = RwSignal::new(Vec::<WorkedWith>::new());
        let role = RwSignal::new(Role::Author);
        let invite_refused = RwSignal::new(None);
        let inviting = Act::new(move |inviting: Inviting, _: Here| {
            invite_refused.set(None);
            let asked = match &inviting {
                Inviting::Typed => Some(Asked {
                    emails: people.emails(),
                    accounts: people.picked_ids(),
                    scope: into.with_value(|into| scope_of(into, role.get_untracked())),
                }),
                Inviting::Again(id) => {
                    untrack(|| invitations.shown_one(id)).map(|held| match &held.to {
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
                    })
                }
            };

            async move {
                let Some(asked) = asked else {
                    return;
                };
                let picked = asked.accounts.clone();
                match service::invite(asked.emails, asked.accounts, &asked.scope).await {
                    Ok(made) => {
                        let mut listed: Vec<_> = made.into_iter().map(held).collect();
                        listed.extend(still_listed(invitations));
                        invitations.take_in_all(listed);
                        _ = worked_with.try_update(|offered| {
                            offered.retain(|each: &WorkedWith| !picked.contains(&each.account))
                        });
                        if inviting == Inviting::Typed {
                            people.clear();
                        }
                    }
                    Err(failed) => _ = invite_refused.try_set(Some(failed)),
                }
            }
        });

        Self {
            into,
            invitations,
            next: RwSignal::new(None),
            loading: RwSignal::new(false),
            refused,
            people,
            worked_with,
            role,
            inviting,
            invite_refused,
        }
    }

    pub fn load(self, after: Option<String>) {
        if self.loading.get_untracked() {
            return;
        }
        self.loading.set(true);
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
        task::spawn_local(async move {
            match service::list_invitations(&into, after.as_deref()).await {
                Ok(page) => {
                    let mut listed = still_listed(self.invitations);
                    listed.extend(page.invitations.into_iter().map(held));
                    self.invitations.take_in_all(listed);
                    _ = self.next.try_set(page.next);
                }
                Err(failed) => _ = self.refused.try_set(Some(failed)),
            }
            _ = self.loading.try_set(false);
        });
    }

    pub(super) fn withdraw(self, id: String) {
        self.refused.set(None);
        let ending = self.invitations.ending(&id, Intent::Withdraw);
        task::spawn_local(async move {
            ending.await;
        });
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
    accounts: Vec<String>,
    scope: Scope,
}

fn held(invitation: ListedInvitation) -> (String, ListedInvitation) {
    (invitation.id.clone(), invitation)
}

fn still_listed(
    invitations: WorkingCopies<String, ListedInvitation, Intent>,
) -> Vec<(String, ListedInvitation)> {
    invitations.confirmed_all()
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
    use crate::invitations::listed::Status;
    use crate::working_copy::Intent as _;

    fn an_open_invitation() -> ListedInvitation {
        held(ListedInvitation {
            id: "invitation_1".to_owned(),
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
}
