use fluent_bundle::FluentArgs;
use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev};

use crate::dialog;
use crate::projects::model::Project;
use crate::projects::overlays::Overlays;
use crate::projects::workspace::Workspace;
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
        let mut args = FluentArgs::new();
        args.set("name", project.with_value(|project| project.name.clone()));

        speech.say_with_args("trash-project-fate", &args)
    };

    dialog::modal(
        Signal::derive(speech::said("trash-project-dialog")),
        "",
        move || overlays.dismiss(),
        (
            html::p().child(fate),
            html::div().class("dialog-actions").child((
                html::button()
                    .on(ev::click, move |_| overlays.dismiss())
                    .child(speech::said("trash-project-cancel")),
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
            )),
        ),
    )
}
