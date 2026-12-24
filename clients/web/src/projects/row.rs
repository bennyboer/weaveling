use leptos::html;
use leptos::html::Input;
use leptos::prelude::*;
use leptos::{IntoView, ev, view};
use leptos_router::components::A;

use crate::members::roles::Roles;
use crate::projects::model::Project;
use crate::projects::overlays::Overlays;
use crate::projects::workspace::Workspace;
use crate::shared::browser::moment;
use crate::shared::browser::route;
use crate::shared::components::disclosure;
use crate::speech;

/// A project in the workspace's list: its name leading into it, when it last changed, and its menu;
/// while it is renamed, a field for the new name in place of the name.
#[derive(Clone, Copy)]
pub struct ProjectRow {
    project: StoredValue<Project>,
    renaming: RwSignal<bool>,
    draft: RwSignal<String>,
    field: NodeRef<Input>,
    menu_button: NodeRef<html::Button>,
    owning: Memo<bool>,
    workspace: Workspace,
    overlays: Overlays,
}

impl ProjectRow {
    pub fn of(project: Project, workspace: Workspace, overlays: Overlays) -> Self {
        let roles = expect_context::<Roles>();
        let owned = project.id.to_string();
        let row = Self {
            draft: RwSignal::new(project.name.clone()),
            project: StoredValue::new(project),
            renaming: RwSignal::new(false),
            field: NodeRef::new(),
            menu_button: NodeRef::new(),
            owning: Memo::new(move |_| roles.owns(&owned)),
            workspace,
            overlays,
        };
        row.focus_the_field_once_shown();

        row
    }

    fn focus_the_field_once_shown(self) {
        Effect::new(move |_| {
            if let Some(input) = self.field.get() {
                input.set_value(&self.draft.get_untracked());
                let _ = input.focus();
                input.select();
            }
        });
    }

    fn begin_renaming(self) {
        self.renaming.set(true);
    }

    fn stop_renaming(self) {
        self.renaming.set(false);
    }

    /// Renames the project to the name drafted, unless it is blank.
    fn rename(self) {
        let next = self.draft.get();
        if next.trim().is_empty() {
            return;
        }

        self.renaming.set(false);
        self.workspace
            .rename(self.project.with_value(|project| project.id.clone()), next);
    }

    fn blank(self) -> bool {
        self.draft.with(|draft| draft.trim().is_empty())
    }

    fn menu_open(self) -> bool {
        self.project
            .with_value(|project| self.overlays.menu.is_open(&project.id))
    }

    pub fn view(self) -> impl IntoView {
        let stamp = self
            .project
            .with_value(|project| moment::human_time(project.updated_at));

        html::li().child((
            move || match self.renaming.get() {
                true => self.name_field().into_any(),
                false => self.name().into_any(),
            },
            html::span().class("stamp").child(stamp),
            move || match self.renaming.get() {
                true => self.renaming_actions().into_any(),
                false => self.menu().into_any(),
            },
        ))
    }

    fn name(self) -> impl IntoView {
        let (name, href) = self.project.with_value(|project| {
            (
                project.name.clone(),
                route::project(&project.id, &project.name),
            )
        });

        view! {
            <A href=href attr:class="name">
                {name}
            </A>
        }
    }

    fn name_field(self) -> impl IntoView {
        html::input()
            .r#type("text")
            .node_ref(self.field)
            .prop("value", move || self.draft.get())
            .on(ev::input, move |event| {
                self.draft.set(event_target_value(&event))
            })
            .on(ev::keydown, move |event| {
                if event.key() == "Enter" {
                    self.rename();
                }
            })
    }

    fn renaming_actions(self) -> impl IntoView {
        html::div().class("actions").child((
            html::button()
                .disabled(move || self.blank())
                .attr("aria-busy", move || {
                    self.project
                        .with_value(|project| self.workspace.changing(&project.id))
                })
                .on(ev::click, move |_| self.rename())
                .child(speech::said("project-rename-save")),
            html::button()
                .on(ev::click, move |_| self.stop_renaming())
                .child(speech::said("project-rename-cancel")),
        ))
    }

    /// The menu that renames or trashes the project, which only its owner sees.
    /// Escape closes it and gives the focus back to its button, as trashing does before it asks.
    fn menu(self) -> impl IntoView {
        html::div()
            .class("actions")
            .on(ev::click, crate::shared::components::clicks::kept_inside)
            .on(
                ev::keydown,
                disclosure::closed_on_escape(
                    move || self.menu_open(),
                    move || self.overlays.menu.close(),
                    self.menu_button,
                ),
            )
            .child((
                move || self.owning.get().then(|| self.menu_button()),
                move || self.menu_open().then(|| self.menu_items()),
            ))
    }

    fn menu_button(self) -> impl IntoView {
        html::button()
            .node_ref(self.menu_button)
            .class("menu-button")
            .attr("aria-label", speech::said("project-more-actions"))
            .attr("aria-expanded", move || self.menu_open().to_string())
            .on(ev::click, move |_| {
                self.project
                    .with_value(|project| self.overlays.menu.toggle(&project.id))
            })
            .child(crate::projects::row::kebab())
    }

    fn menu_items(self) -> impl IntoView {
        html::div().class("menu").child((
            html::button()
                .on(ev::click, move |_| {
                    self.overlays.menu.close();
                    self.begin_renaming();
                })
                .child(speech::said("project-rename")),
            html::button()
                .class("danger")
                .on(ev::click, move |_| {
                    self.overlays.menu.close();
                    disclosure::focus_given_back(self.menu_button);
                    self.overlays.ask_to_trash(self.project.get_value());
                })
                .child(speech::said("project-trash")),
        ))
    }
}

fn kebab() -> impl IntoView {
    view! {
        <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="3" r="1.5" fill="currentColor" />
            <circle cx="8" cy="8" r="1.5" fill="currentColor" />
            <circle cx="8" cy="13" r="1.5" fill="currentColor" />
        </svg>
    }
}
