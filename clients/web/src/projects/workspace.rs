use std::future::Future;
use std::time::Duration;

use leptos::prelude::*;
use leptos::task;

use crate::projects::arriving;
use crate::projects::arriving::Opening;
use crate::projects::intent::Intent;
use crate::projects::model;
use crate::projects::model::{Membership, Project, ProjectDetails, ProjectId, TrashedProject};
use crate::projects::service;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::live::Subscription;
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy::{Awaited, WorkingCopies};
use live_contract::FrameDTO;

pub(super) type Listed = WorkingCopies<ProjectId, Project, Intent>;
type Trashed = WorkingCopies<ProjectId, TrashedProject, Intent>;

#[derive(Clone, Copy)]
pub struct Workspace {
    listed: Listed,
    problem: Refused,
    opening: RwSignal<Opening>,
    creating: Act<(String, ProjectDetails)>,
    creation_refused: Refused,
    trashed: Trashed,
}

impl Workspace {
    pub fn listing(with_accounts: bool) -> Self {
        let problem = Refused::new();
        let failed = move |failure| problem.tell(failure);
        let listed = crate::projects::workspace::listed_copies(failed);
        let opening = RwSignal::new(Opening::Idle);
        let creation_refused = Refused::new();

        let workspace = Self {
            listed,
            problem,
            opening,
            creating: Act::new(move |(name, details): (String, ProjectDetails), _: Here| {
                opening.set(Opening::Idle);
                async move {
                    let outcome = service::create(&name, &details).await;
                    if let Ok(created) = &outcome {
                        listed.take_in(created.id.clone(), created.clone());
                        opening.set(Opening::SettingUpTotp);
                        arriving::open_once_it_answers(opening, created.clone(), Duration::ZERO);
                    }

                    match outcome {
                        Ok(_) => creation_refused.clear(),
                        Err(failure) => creation_refused.tell(failure),
                    }
                }
            }),
            creation_refused,
            trashed: crate::projects::workspace::trashed_copies(failed),
        };
        workspace.read_the_trash(None);
        workspace.follow_the_projects();
        if with_accounts {
            workspace.follow_the_memberships();
        }

        workspace
    }

    fn follow_the_projects(self) {
        StoredValue::new_local(Subscription::start(
            "projects",
            &[("mine", "true")],
            move |told: FrameDTO| self.heard(told),
            move || self.read_the_list(None),
        ));
    }

    /// Takes in a project one was let into, and drops one one was let out of;
    /// once the socket opens again, the list is read anew.
    fn follow_the_memberships(self) {
        let listed = self.listed;
        let reconnected = StoredValue::new(false);
        StoredValue::new_local(Subscription::start(
            "members",
            &[("mine", "true")],
            move |told: FrameDTO| match model::membership_in(told) {
                Some(Membership::Begun(project)) => {
                    arriving::take_in_joined(listed, project, Duration::ZERO)
                }
                Some(Membership::Ended(project)) => listed.forget(&project),
                None => {}
            },
            move || {
                if reconnected.get_value() {
                    self.read_the_list(None);
                }
                reconnected.set_value(true);
            },
        ));
    }

    fn heard(self, told: FrameDTO) {
        if let Some(awaited) = model::awaited_in_the_trash(&told) {
            self.read_the_trash(Some(awaited));
        }
        let awaited = model::awaited_in_the_list(&told);
        self.listed.heard(told, model::changed_by, move || {
            self.read_the_list(awaited.clone())
        });
    }

    fn read_the_list(self, awaited: Option<Awaited<ProjectId>>) {
        let reading = self.listed.read_all(
            || async { Ok(by_id(service::list().await?, |project| &project.id)) },
            awaited,
        );
        self.told_if_failed(reading);
    }

    fn read_the_trash(self, awaited: Option<Awaited<ProjectId>>) {
        let reading = self.trashed.read_all(
            || async { Ok(by_id(service::in_the_trash().await?, |project| &project.id)) },
            awaited,
        );
        self.told_if_failed(reading);
    }

    fn told_if_failed(self, reading: impl Future<Output = Result<(), ApiError>> + 'static) {
        let problem = self.problem;
        task::spawn_local(async move {
            if let Err(failure) = reading.await {
                problem.tell(failure);
            }
        });
    }

    pub fn projects(self) -> Vec<Project> {
        crate::projects::workspace::newest_first(self.listed.shown())
    }

    pub fn problem(self) -> Option<ApiError> {
        self.problem.failure()
    }

    pub fn loading(self) -> bool {
        !self.listed.is_read() && !self.problem.any()
    }

    pub fn creating(self) -> Signal<bool> {
        let (creating, opening) = (self.creating, self.opening);

        Signal::derive(move || {
            creating.running() || matches!(opening.get(), Opening::SettingUpTotp)
        })
    }

    pub fn setting_up(self) -> Signal<bool> {
        let opening = self.opening;

        Signal::derive(move || matches!(opening.get(), Opening::SettingUpTotp))
    }

    pub fn created(self) -> Signal<Option<Project>> {
        let opening = self.opening;

        Signal::derive(move || match opening.get() {
            Opening::Opened(project) => Some(project),
            _ => None,
        })
    }

    pub fn refused_creation(self) -> Signal<Option<ApiError>> {
        let (refused, opening) = (self.creation_refused, self.opening);

        Signal::derive(move || match opening.get() {
            Opening::Unopened(failure) => Some(failure),
            _ => refused.failure(),
        })
    }

    pub fn create(self, name: String, details: ProjectDetails) {
        self.creating.start((name, details));
    }

    /// The `aria-busy` value for the controls that rename or trash a project.
    /// It is set while a change the author made to the project has no answer yet.
    pub fn changing(self, id: &ProjectId) -> Option<&'static str> {
        self.listed.unanswered_on(id).then_some("true")
    }

    pub fn rename(self, id: ProjectId, name: String) {
        self.problem.clear();
        self.listed.intend(&id, Intent::Rename { name });
    }

    pub fn trash(self, id: ProjectId) {
        self.problem.clear();
        let ending = self.listed.ending(&id, Intent::Trash);

        task::spawn_local(async move {
            if ending.await {
                self.read_the_trash(Some(Awaited::Held { id, at_least: 0 }));
            }
        });
    }

    pub fn in_the_trash(self) -> Vec<TrashedProject> {
        self.trashed
            .shown()
            .into_iter()
            .filter(|project| !project.restored)
            .collect()
    }

    pub fn trash_asked(self) -> bool {
        self.trashed.is_read()
    }

    pub fn restoring(self, id: &ProjectId) -> Option<&'static str> {
        self.trashed.unanswered_on(id).then_some("true")
    }

    pub fn restore(self, id: ProjectId) {
        self.problem.clear();
        let ending = self.trashed.ending(&id, Intent::Restore);

        task::spawn_local(async move {
            if ending.await {
                self.read_the_list(Some(Awaited::Held { id, at_least: 0 }));
            }
        });
    }
}

fn by_id<T>(found: Vec<T>, id: impl Fn(&T) -> &ProjectId) -> Vec<(ProjectId, T)> {
    found
        .into_iter()
        .map(|held| (id(&held).clone(), held))
        .collect()
}

/// The projects of the list, each renamed or trashed through its own working copy.
fn listed_copies(failed: impl Fn(ApiError) + 'static) -> Listed {
    WorkingCopies::new(
        |id: ProjectId, on: Project, intent: Intent| async move {
            match intent {
                Intent::Rename { name } => service::rename(&id, &name, on.version).await,
                Intent::Trash => {
                    service::trash(&id, on.version).await?;
                    Ok(on)
                }
                Intent::ChangeDetails { .. } | Intent::Restore => Err(ApiError::Unexpected),
            }
        },
        |id: ProjectId| async move { service::still_listed(&id).await },
        failed,
    )
}

/// The projects in the trash, each restored through its own working copy.
fn trashed_copies(failed: impl Fn(ApiError) + 'static) -> Trashed {
    WorkingCopies::new(
        |id: ProjectId, on: TrashedProject, intent: Intent| async move {
            match intent {
                Intent::Restore => {
                    service::restore(&id, on.version).await?;
                    Ok(on)
                }
                Intent::Rename { .. } | Intent::ChangeDetails { .. } | Intent::Trash => {
                    Err(ApiError::Unexpected)
                }
            }
        },
        |id: ProjectId| async move {
            service::in_the_trash()
                .await?
                .into_iter()
                .find(|held| held.id == id)
                .ok_or(ApiError::NotFound("project"))
        },
        failed,
    )
}

/// The projects not trashed, the newest first.
fn newest_first(listed: Vec<Project>) -> Vec<Project> {
    let mut shown: Vec<Project> = listed
        .into_iter()
        .filter(|project| !project.trashed)
        .collect();
    shown.sort_by(|one, other| other.id.cmp(&one.id));

    shown
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::projects::model::Version;

    fn a_project(id: &str, trashed: bool) -> Project {
        Project {
            id: ProjectId::from(id.to_owned()),
            version: Version::from(1),
            name: id.to_owned(),
            updated_at: datetime!(2026-12-18 12:00 UTC),
            trashed,
        }
    }

    #[test]
    fn the_projects_not_trashed_show_the_newest_first() {
        // given: projects started one after the other, one of them trashed
        let listed = vec![
            a_project("project_1", false),
            a_project("project_3", false),
            a_project("project_2", true),
        ];

        // when: they are shown
        let shown = crate::projects::workspace::newest_first(listed);

        // then: the newest comes first, and the one trashed is not among them
        assert_eq!(
            shown,
            vec![a_project("project_3", false), a_project("project_1", false)]
        );
    }
}
