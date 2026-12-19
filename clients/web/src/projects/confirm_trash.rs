use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev};

use crate::projects::model::Project;
use crate::projects::overlays::Overlays;
use crate::projects::workspace::Workspace;
use crate::shared::components::dialog;
use crate::speech;
use crate::speech::Speech;

/// The dialog asking whether a project goes into the trash, shown while one is to be confirmed.
pub fn dialog(workspace: Workspace, overlays: Overlays) -> impl IntoView {
    move || {
        overlays
            .confirming()
            .get()
            .map(|project| crate::projects::confirm_trash::asked(project, workspace, overlays))
    }
}

/// The dialog asking whether a project goes into the trash, and what becomes of it there.
fn asked(project: Project, workspace: Workspace, overlays: Overlays) -> impl IntoView {
    let speech = expect_context::<Speech>();
    let project = StoredValue::new(project);
    let fate = move || {
        project.with_value(|project| {
            speech.say_with(
                "trash-project-fate",
                &[("name", project.name.as_str().into())],
            )
        })
    };

    dialog::modal(
        Signal::derive(speech::said("trash-project-dialog")),
        "",
        move || overlays.dismiss(),
        (
            html::p().child(fate),
            dialog::actions(
                move || overlays.dismiss(),
                html::button()
                    .class("danger")
                    .attr("aria-busy", move || {
                        project.with_value(|project| workspace.changing(&project.id))
                    })
                    .on(ev::click, move |_| {
                        let id = project.with_value(|project| project.id.clone());
                        overlays.dismiss();
                        workspace.trash(id);
                    })
                    .child(speech::said("trash-project-confirm")),
            ),
        ),
    )
}
