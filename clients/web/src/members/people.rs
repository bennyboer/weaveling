use std::future::Future;

use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};
use leptos_router::hooks;

use crate::accounts::model::AccountId;
use crate::accounts::{CurrentSession, SignInState};
use crate::members::intent::Intent;
use crate::members::leaving;
use crate::members::model::{Member, Members, Role};
use crate::members::service;
use crate::projects::intent::Intent as ProjectIntent;
use crate::projects::model::ProjectId;
use crate::projects::open_project::OpenProject;
use crate::shared::browser::route;
use crate::shared::components::avatar;
use crate::shared::components::blocks;
use crate::shared::components::blocks::Row;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::live::Subscription;
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy::WorkingCopy;
use crate::speech;
use live_contract::FrameDTO;

/// The people of a project as its members see them, each in their role,
/// with what an owner may change and what each may do about themselves.
/// Built once for a project, it reads the members and follows them live.
#[derive(Clone, Copy)]
pub struct People {
    session: CurrentSession,
    open_project: OpenProject,
    project: StoredValue<ProjectId>,
    working: WorkingCopy<Members, Intent>,
    refused: Refused,
    /// Whether the dialog shows that asks the only owner how to leave.
    leaving: RwSignal<bool>,
    following: StoredValue<Option<Subscription>, LocalStorage>,
}

impl People {
    pub fn asked(project: ProjectId) -> Self {
        let project = StoredValue::new(project);
        let refused = Refused::new();
        let working = WorkingCopy::new(
            move |on: Members, intent: Intent| {
                let project = project.get_value();

                async move { crate::members::people::sent(&project, &on, intent).await }
            },
            move || {
                let project = project.get_value();

                async move { service::members_of(&project).await }
            },
            move |failure| refused.tell(failure),
        );
        let people = Self {
            session: expect_context::<CurrentSession>(),
            open_project: expect_context::<OpenProject>(),
            project,
            working,
            refused,
            leaving: RwSignal::new(false),
            following: StoredValue::new_local(None),
        };
        people.following.set_value(Some(Subscription::start(
            "members",
            &[("project", people.project.get_value().as_str())],
            move |_: FrameDTO| people.working.read_again(),
            move || people.working.read_again(),
        )));

        people
    }

    pub(super) fn own(self) -> Option<AccountId> {
        match self.session.state() {
            SignInState::SignedIn(account) => Some(account.account),
            _ => None,
        }
    }

    pub(super) fn members(self) -> Vec<Member> {
        self.working
            .shown()
            .map(|members| members.people)
            .unwrap_or_default()
    }

    pub fn owning(self) -> bool {
        crate::members::people::owns(&self.members(), self.own().as_ref())
    }

    fn the_only_owner(self) -> bool {
        crate::members::people::the_only_owner(&self.members(), self.own().as_ref())
    }

    fn change_role(self, account: AccountId, to: Role) {
        self.refused.clear();
        self.working.intend(Intent::ChangeRole { account, to });
    }

    pub(super) fn hand_over_and_leave(self, to: AccountId, then: impl Fn() + 'static) {
        let Some(own) = self.own() else {
            return;
        };
        self.refused.clear();
        let working = self.working;
        let handed = working.intended(Intent::ChangeRole {
            account: to,
            to: Role::Owner,
        });
        self.once_landed(
            async move {
                handed.await?;
                working.intended(Intent::Remove { account: own }).await
            },
            then,
        );
    }

    pub(super) fn trash_project(self, then: impl Fn() + 'static) {
        let project = self.project.get_value();
        self.refused.clear();
        self.once_landed(
            self.open_project.intended(&project, ProjectIntent::Trash),
            then,
        );
    }

    /// Leaves the project, or asks how to, where you are its only owner.
    fn leave_or_ask(self, then: impl Fn() + 'static) {
        if self.the_only_owner() {
            self.leaving.set(true);
            return;
        }
        let Some(own) = self.own() else {
            return;
        };
        self.refused.clear();
        self.once_landed(self.working.intended(Intent::Remove { account: own }), then);
    }

    pub(super) fn stop_leaving(self) {
        self.leaving.set(false);
    }

    fn once_landed(
        self,
        landing: impl Future<Output = Result<(), ApiError>> + 'static,
        then: impl FnOnce() + 'static,
    ) {
        task::spawn_local(async move {
            match landing.await {
                Ok(()) => then(),
                Err(failure) => self.refused.tell(failure),
            }
        });
    }

    fn remove(self, account: AccountId) {
        self.refused.clear();
        self.working.intend(Intent::Remove { account });
    }

    pub fn view(self) -> impl IntoView {
        let navigate = StoredValue::new_local(hooks::use_navigate());
        let left =
            move || navigate.with_value(|navigate| navigate(route::WORKSPACE, Default::default()));

        (
            self.refused.shown(),
            move || self.leaving.get().then(|| leaving::leaving(self, left)),
            html::div().class("members").child(blocks::rows(move || {
                let own = self.own();
                let owning = self.owning();
                self.members()
                    .into_iter()
                    .map(|member| {
                        let yourself = own.as_ref() == Some(&member.account);
                        self.listed(member, yourself, owning, left)
                    })
                    .collect_view()
            })),
        )
    }

    fn listed(
        self,
        member: Member,
        yourself: bool,
        owning: bool,
        left: impl Fn() + Copy + 'static,
    ) -> impl IntoView {
        let (held, choice) = if yourself && self.the_only_owner() {
            (Some(blocks::mark(speech::said("members-only-owner"))), None)
        } else if owning {
            (None, Some(self.role_choice(&member)))
        } else {
            (
                Some(blocks::mark(speech::said(member.role.message()))),
                None,
            )
        };
        let action = self.action(&member, yourself, owning, left);
        let pictured = avatar::avatar(
            member.account.as_str(),
            member.name.as_deref(),
            member.picture.as_deref(),
        );
        let named = member.name;

        blocks::row(Row {
            leading: pictured,
            name: (
                move || crate::members::people::shown_name(&named),
                yourself.then(|| html::span().class("you").child(speech::said("members-you"))),
            ),
            detail: member.email.unwrap_or_default(),
            marks: held,
            actions: (choice, action),
        })
    }

    /// What may be done about a member: leaving where it is you, removing them where you own the project.
    fn action(
        self,
        member: &Member,
        yourself: bool,
        owning: bool,
        left: impl Fn() + Copy + 'static,
    ) -> Option<AnyView> {
        if yourself {
            return Some(
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| self.leave_or_ask(left))
                    .child(speech::said("members-leave"))
                    .into_any(),
            );
        }
        let account = StoredValue::new(member.account.clone());

        owning.then(|| {
            html::button()
                .r#type("button")
                .class("danger")
                .on(ev::click, move |_| self.remove(account.get_value()))
                .child(speech::said("members-remove"))
                .into_any()
        })
    }

    fn role_choice(self, member: &Member) -> impl IntoView + use<> {
        let account = StoredValue::new(member.account.clone());
        let named = member.name.clone();
        let held = member.role;

        html::select()
            .class("role")
            .attr("aria-label", move || {
                speech::say_with(
                    "members-role-of",
                    &[("name", crate::members::people::shown_name(&named).into())],
                )
            })
            .on(ev::change, move |event| {
                if let Some(to) = Role::of(&event_target_value(&event)) {
                    self.change_role(account.get_value(), to);
                }
            })
            .child(
                Role::ALL
                    .into_iter()
                    .map(|offered| {
                        html::option()
                            .value(offered.named())
                            .prop("selected", offered == held)
                            .child(speech::said(offered.message()))
                    })
                    .collect::<Vec<_>>(),
            )
    }
}

/// Carries out an intent on the members of a project; a removal reads the members anew where they moved on.
async fn sent(project: &ProjectId, on: &Members, intent: Intent) -> Result<Members, ApiError> {
    match &intent {
        Intent::ChangeRole { account, to } => {
            service::change_role(project, account, *to, on.version).await
        }
        Intent::Remove { account } => {
            service::remove(project, account, on.version).await?;
            Ok(service::members_of(project)
                .await
                .ok()
                .filter(|read| read.version > on.version)
                .unwrap_or_else(|| intent.landed_on(on)))
        }
    }
}

/// Whether `own` is an owner among the members.
fn owns(members: &[Member], own: Option<&AccountId>) -> bool {
    members
        .iter()
        .any(|member| member.role == Role::Owner && own == Some(&member.account))
}

/// Whether `own` is an owner among the members, and the only one.
fn the_only_owner(members: &[Member], own: Option<&AccountId>) -> bool {
    crate::members::people::owns(members, own)
        && members
            .iter()
            .filter(|member| member.role == Role::Owner)
            .count()
            == 1
}

pub fn people(people: People) -> impl IntoView {
    people.view()
}

pub(super) fn shown_name(named: &Option<String>) -> String {
    named
        .clone()
        .unwrap_or_else(|| speech::say("members-unnamed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_member(account: &str, role: Role) -> Member {
        Member {
            account: AccountId::from(account.to_owned()),
            role,
            name: None,
            email: None,
            picture: None,
        }
    }

    #[test]
    fn one_of_two_owners_owns_the_project_but_is_not_its_only_owner() {
        // given:
        let members = [
            a_member("account_ada", Role::Owner),
            a_member("account_grace", Role::Owner),
        ];

        // expect:
        assert!(crate::members::people::owns(
            &members,
            Some(&AccountId::from("account_ada".to_owned()))
        ));
        // and:
        assert!(!crate::members::people::the_only_owner(
            &members,
            Some(&AccountId::from("account_ada".to_owned()))
        ));
    }

    #[test]
    fn the_one_owner_among_authors_is_the_only_owner() {
        // given:
        let members = [
            a_member("account_ada", Role::Owner),
            a_member("account_grace", Role::Author),
        ];

        // expect:
        assert!(crate::members::people::the_only_owner(
            &members,
            Some(&AccountId::from("account_ada".to_owned()))
        ));
        // and:
        assert!(!crate::members::people::owns(
            &members,
            Some(&AccountId::from("account_grace".to_owned()))
        ));
    }

    #[test]
    fn nobody_signed_in_owns_nothing() {
        // given:
        let members = [a_member("account_ada", Role::Owner)];

        // expect:
        assert!(!crate::members::people::owns(&members, None));
    }
}
