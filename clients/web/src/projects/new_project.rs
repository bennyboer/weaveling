use leptos::html::{self, Input};
use leptos::prelude::*;
use leptos::{IntoView, ev};
use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::dialog;
use crate::problem;
use crate::projects::details_form;
use crate::projects::details_form::DetailsDraft;
use crate::projects::languages;
use crate::projects::model::{ProjectDetails, ProjectId};
use crate::projects::workspace::Workspace;
use crate::route;
use crate::speech;

/// A new project, begun by its working title and set up in a dialog with its details;
/// once it is there, the page goes into it.
#[derive(Clone, Copy)]
pub struct NewProject {
    workspace: Workspace,
    draft: RwSignal<String>,
    /// Whether the dialog asks for the project's details.
    asking: RwSignal<bool>,
}

impl NewProject {
    pub fn in_workspace(workspace: Workspace) -> Self {
        let new = Self {
            workspace,
            draft: RwSignal::new(String::new()),
            asking: RwSignal::new(false),
        };
        new.go_into_the_project_once_it_lands();

        new
    }

    fn blank(self) -> bool {
        self.draft.with(|draft| draft.trim().is_empty())
    }

    /// Asks for the details of a project with the title drafted, unless it is blank.
    fn ask(self) {
        if !self.draft.with_untracked(|draft| draft.trim().is_empty()) {
            self.asking.set(true);
        }
    }

    fn stop_asking(self) {
        self.asking.set(false);
    }

    fn go_into_the_project_once_it_lands(self) {
        let created = self.workspace.created();
        let navigate = hooks::use_navigate();

        Effect::new(move |before: Option<Option<ProjectId>>| {
            let landed = created.get();
            let now = landed.as_ref().map(|project| project.id.clone());

            if let (Some(before), Some(project)) = (before, landed)
                && before.as_ref() != Some(&project.id)
            {
                self.draft.set(String::new());
                self.asking.set(false);
                navigate(
                    &route::project(&project.id, &project.name),
                    NavigateOptions::default(),
                );
            }

            now
        });
    }

    pub fn view(self) -> impl IntoView {
        let creating = self.workspace.creating();

        html::div().class("new-project").child((
            html::input()
                .r#type("text")
                .placeholder(speech::said("new-project-working-title"))
                .prop("value", move || self.draft.get())
                .on(ev::input, move |event| {
                    self.draft.set(event_target_value(&event))
                })
                .on(ev::keydown, move |event| {
                    if event.key() == "Enter" {
                        self.ask();
                    }
                }),
            html::button()
                .disabled(move || self.blank() || creating.get())
                .on(ev::click, move |_| self.ask())
                .child(speech::said("new-project-create")),
            move || {
                self.asking
                    .get()
                    .then(|| NewProjectDetails::of(self).view())
            },
        ))
    }
}

/// The dialog asking for a new project's details, which creates it.
/// What was refused shows only once creating it was attempted, until the details are edited.
#[derive(Clone, Copy)]
struct NewProjectDetails {
    new: NewProject,
    details: DetailsDraft,
    title: NodeRef<Input>,
    attempted: RwSignal<bool>,
}

impl NewProjectDetails {
    fn of(new: NewProject) -> Self {
        Self {
            new,
            details: DetailsDraft::of(
                new.draft,
                &ProjectDetails {
                    language: languages::the_browser_s().map(str::to_owned),
                    quotation: None,
                    description: String::new(),
                },
            ),
            title: NodeRef::new(),
            attempted: RwSignal::new(false),
        }
    }

    /// Creates the project with the title and the details drafted, unless the title is blank.
    fn create(self) {
        let name = self.new.draft.get_untracked();
        if name.trim().is_empty() {
            return;
        }

        self.attempted.set(true);
        self.new.workspace.create(name, self.details.details());
    }

    fn view(self) -> impl IntoView {
        let setting_up = self.new.workspace.setting_up();
        let refused = self.new.workspace.refused_creation();

        dialog::modal(
            Signal::derive(speech::said("new-project-dialog")),
            "project-details",
            move || self.new.stop_asking(),
            (
                details_form::details_fields(
                    self.details,
                    self.title,
                    move || self.attempted.set(false),
                    move || self.create(),
                ),
                move || {
                    setting_up.get().then(|| {
                        html::p()
                            .class("hint")
                            .role("status")
                            .child(speech::said("new-project-setting-up"))
                    })
                },
                move || {
                    self.attempted
                        .get()
                        .then(|| refused.get())
                        .flatten()
                        .map(problem::problem)
                },
                self.actions(),
            ),
        )
    }

    fn actions(self) -> impl IntoView {
        let creating = self.new.workspace.creating();
        let setting_up = self.new.workspace.setting_up();

        html::div().class("dialog-actions").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.new.stop_asking())
                .child(speech::said("new-project-cancel")),
            html::button()
                .r#type("button")
                .class("primary")
                .disabled(move || self.new.blank() || setting_up.get())
                .attr("aria-busy", move || creating.get().then_some("true"))
                .on(ev::click, move |_| self.create())
                .child(speech::said("new-project-confirm")),
        ))
    }
}
