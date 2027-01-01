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
/// how it is taken out again at once, and the way to the trash, for whoever may open it.
pub struct WentIntoTheTrash {
    pub saying: Said,
    pub undo: Arc<dyn Fn() + Send + Sync>,
    pub open_trash: Option<Arc<dyn Fn() + Send + Sync>>,
}

/// Says that things went into the trash, in a toast that undoes it at once
/// or leads to the trash, where they can be restored later.
pub fn tell(toasts: Toasts, went: WentIntoTheTrash) {
    let WentIntoTheTrash {
        saying,
        undo,
        open_trash,
    } = went;
    let undo = Answer {
        label: Arc::new(|| speech::say("toast-undo")),
        chosen: undo,
    };
    let open = open_trash.map(|open_trash| Answer {
        label: Arc::new(|| speech::say("toast-open-trash")),
        chosen: open_trash,
    });

    toasts.tell_answerable(saying, open.into_iter().chain([undo]).collect());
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
pub fn restoring(
    kind: TrashedKind,
    ids: Vec<String>,
    refused: Refused,
) -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(move || {
        let ids = ids.clone();
        task::spawn_local(async move {
            for id in ids {
                if let Err(failure) = service::restore(kind, &id).await {
                    refused.tell(failure);
                }
            }
        });
    })
}
