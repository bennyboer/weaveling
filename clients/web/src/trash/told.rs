use std::sync::Arc;

use leptos::prelude::*;
use leptos::task;
use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::projects::model::ProjectId;
use crate::shared::browser::route;
use crate::shared::components::toasts::{Answer, Said, Toasts};
use crate::shared::networking::problem::Refused;
use crate::speech;
use crate::trash::model::TrashedKind;
use crate::trash::service;

/// What went into a project's trash, as a toast tells it: what it says,
/// the things it may take out again at once, and where a failure to do so is shown.
pub struct WentIntoTheTrash {
    pub saying: Said,
    pub kind: TrashedKind,
    pub ids: Vec<String>,
    pub open_trash: Arc<dyn Fn() + Send + Sync>,
    /// Told of each thing taken out of the trash again, by its id.
    pub restored: Arc<dyn Fn(&str) + Send + Sync>,
    pub refused: Refused,
}

/// Says that things went into the trash, in a toast that undoes it at once
/// or leads to the trash, where they can be restored later.
pub fn tell(toasts: Toasts, went: WentIntoTheTrash) {
    let WentIntoTheTrash {
        saying,
        kind,
        ids,
        open_trash,
        restored,
        refused,
    } = went;
    let undo = Answer {
        label: Arc::new(|| speech::say("toast-undo")),
        chosen: Arc::new(move || {
            crate::trash::told::restore(kind, ids.clone(), restored.clone(), refused);
        }),
    };
    let open = Answer {
        label: Arc::new(|| speech::say("toast-open-trash")),
        chosen: open_trash,
    };

    toasts.tell_answerable(saying, vec![open, undo]);
}

/// The way to the project's trash, made as a view opens, as only then the router can be asked for it.
/// A toast outlives the view, so once the view is left, the trash is loaded as a page of its own.
pub fn opening_the_trash(project: &ProjectId) -> Arc<dyn Fn() + Send + Sync> {
    let navigate = StoredValue::new_local(hooks::use_navigate());
    let to = route::trash(&project.to_string());

    Arc::new(move || {
        let routed = navigate.try_with_value(|navigate| navigate(&to, NavigateOptions::default()));
        if routed.is_none() {
            _ = window().location().set_href(&to);
        }
    })
}

/// Takes things out of the trash again, as soon as they went in.
fn restore(
    kind: TrashedKind,
    ids: Vec<String>,
    restored: Arc<dyn Fn(&str) + Send + Sync>,
    refused: Refused,
) {
    task::spawn_local(async move {
        for id in ids {
            match service::restore(kind, &id).await {
                Ok(()) => restored(&id),
                Err(failure) => refused.tell(failure),
            }
        }
    });
}
