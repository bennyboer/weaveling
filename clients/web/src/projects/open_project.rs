use leptos::prelude::*;
use leptos::task;

use crate::projects::intent::Intent;
use crate::projects::model::{DescribedProject, ProjectId, Version};
use crate::projects::service;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::live::{Following, Subscription};
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy::{InOrder, Landed, Versioned, WorkingCopies};
use live_contract::FrameDTO;
use quotation::QuotationMarks;

#[derive(Clone, Copy)]
pub struct OpenProject {
    project: RwSignal<Option<ProjectId>>,
    held: RwSignal<Option<ProjectId>>,
    working: WorkingCopies<ProjectId, DescribedProject, Intent>,
    refused: Refused,
    details_built_on: StoredValue<Option<Version>>,
    following: StoredValue<Option<Subscription>, LocalStorage>,
    in_order: InOrder,
}

impl OpenProject {
    pub fn none() -> Self {
        let details_built_on = StoredValue::new(None);
        let working = WorkingCopies::new(
            move |id: ProjectId, on: DescribedProject, intent: Intent| async move {
                match intent {
                    Intent::Rename { name } => {
                        let renamed = service::rename(&id, &name, on.version).await?;
                        Ok(DescribedProject {
                            version: renamed.version,
                            name: renamed.name,
                            ..on
                        })
                    }
                    Intent::ChangeDetails { details, .. } => {
                        _ = details_built_on.try_set_value(Some(on.version));
                        service::change_details(&id, &details, on.version).await
                    }
                    Intent::Trash => {
                        service::trash(&id, on.version).await?;
                        Ok(DescribedProject {
                            version: on.version.next(),
                            ..on
                        })
                    }
                    Intent::Restore => Err(ApiError::Unexpected),
                }
            },
            |id: ProjectId| async move { service::details(&id).await },
            |_| {},
        );

        Self {
            project: RwSignal::new(None),
            held: RwSignal::new(None),
            working,
            refused: Refused::new(),
            details_built_on,
            following: StoredValue::new_local(None),
            in_order: InOrder::default(),
        }
    }

    pub fn open(self, project: &ProjectId) {
        if self
            .project
            .with_untracked(|held| held.as_ref() == Some(project))
        {
            return;
        }
        if let Some(before) = self.held.get_untracked() {
            self.working.forget(&before);
        }
        self.project.set(Some(project.clone()));
        self.held.set(Some(project.clone()));
        self.refused.clear();
        self.in_order.let_go();
        self.following
            .set_value(Some(Subscription::start_told_not_there(Following {
                topic: "projects",
                about: &[("project", project.to_string().as_str())],
                heard: move |told| self.heard(told),
                opened: move || self.ask(),
                not_there: move || self.ask(),
            })));
    }

    fn ask(self) {
        let Some(project) = self.project.get_untracked() else {
            return;
        };
        let reading = self.working.read_again(&project);

        task::spawn_local(async move {
            if let Err(failure) = reading.await {
                self.let_go(failure);
            }
        });
    }

    fn heard(self, told: FrameDTO) {
        let Some(project) = self.project.get_untracked() else {
            return;
        };
        let Some(held) = self.working.confirmed_one(&project) else {
            return self.ask();
        };
        if held.trashed_by(&told) {
            return self.let_go(service::moved_to_the_trash());
        }

        let version_held = move || self.confirmed().map(|held| held.version());
        let next = move |told: FrameDTO| {
            let (Some(project), Some(held)) = (self.project.get_untracked(), self.confirmed())
            else {
                return true;
            };
            match held.clone().taken_in(told) {
                Some(next) => {
                    if next != held {
                        self.working.take_in(project, next);
                    }
                    true
                }
                None => false,
            }
        };
        self.in_order
            .heard(told, version_held, next, move || self.ask());
    }

    fn confirmed(self) -> Option<DescribedProject> {
        let project = self.project.try_get_untracked().flatten()?;
        self.working.confirmed_one(&project)
    }

    fn let_go(self, failure: ApiError) {
        _ = self.project.try_set(None);
        _ = self.following.try_set_value(None);
        self.refused.tell(failure);
    }

    pub fn described(self) -> Option<DescribedProject> {
        self.held
            .get()
            .and_then(|project| self.working.shown_one(&project))
    }

    pub fn name(self) -> Option<String> {
        self.described().map(|held| held.name)
    }

    pub fn language(self) -> Option<String> {
        self.described().and_then(|held| held.details.language)
    }

    pub fn quotation_marks(self) -> QuotationMarks {
        self.described().map_or_else(
            || QuotationMarks::of_language(None),
            |held| held.details.quotation_marks(),
        )
    }

    pub fn intended(self, project: &ProjectId, intent: Intent) -> Landed {
        self.working.intended(project, intent)
    }

    pub fn details_built_on(self) -> Option<Version> {
        self.details_built_on.get_value()
    }

    pub fn refused(self) -> Option<ApiError> {
        self.refused.failure()
    }
}
