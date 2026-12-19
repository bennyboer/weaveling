use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev, view};

use crate::projects::model::TrashedProject;
use crate::projects::workspace::Workspace;
use crate::shared::browser::moment;
use crate::shared::components::blocks;
use crate::shared::components::blocks::PageFrame;
use crate::shared::networking::problem;
use crate::shell;
use crate::speech;
use crate::speech::Speech;

#[component]
pub fn TrashPage(workspace: Workspace) -> impl IntoView {
    (
        shell::masthead(None),
        blocks::page(PageFrame {
            style_class: "trash-page",
            heading: speech::said("trash-heading"),
            lead: None,
            tabs: (),
            content: (
                move || workspace.problem().map(problem::problem),
                blocks::card(
                    "listed",
                    (
                        move || placeholder(workspace),
                        html::ul()
                            .class("projects trash")
                            .attr("aria-label", speech::said("trash-heading"))
                            .child(view! {
                                <For
                                    each=move || workspace.in_the_trash()
                                    key=|project| project.id.clone()
                                    let:project
                                >
                                    {trashed_row(project, workspace)}
                                </For>
                            }),
                    ),
                ),
            ),
        }),
    )
}

fn placeholder(workspace: Workspace) -> Option<impl IntoView> {
    if !workspace.in_the_trash().is_empty() {
        return None;
    }

    let message = if workspace.trash_asked() {
        "trash-empty"
    } else {
        "loading"
    };

    Some(html::p().class("empty").child(speech::said(message)))
}

fn trashed_row(project: TrashedProject, workspace: Workspace) -> impl IntoView {
    let speech = expect_context::<Speech>();
    let kept_until = moment::human_time(project.until);
    let until = move || {
        speech.say_with(
            "trash-kept-until",
            &[("moment", kept_until.as_str().into())],
        )
    };
    let id = StoredValue::new(project.id);

    html::li().child((
        html::span().class("name").child(project.name),
        html::span().class("stamp").child(until),
        html::div().class("actions").child(
            html::button()
                .attr("aria-busy", move || {
                    id.with_value(|id| workspace.restoring(id))
                })
                .on(ev::click, move |_| workspace.restore(id.get_value()))
                .child(speech::said("trash-restore")),
        ),
    ))
}
