use std::sync::Arc;

use leptos::prelude::*;
use leptos::task;
use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::projects::model::ProjectId;
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::shared::components::toasts::Answer;
use crate::speech;
use crate::trash::model::TrashedKind;
use crate::trash::service;
use crate::writing::desk::WritingDesk;
use crate::writing::side::Side;

/// Moves scenes into the project's trash and says so, in a toast that undoes it at once
/// or leads to the trash, where they can be restored later.
pub fn trash(desk: WritingDesk, scenes: Vec<SceneId>) {
    let Some(first) = scenes.first() else {
        return;
    };
    let named = untrack(|| desk.labels.of_scene(first))
        .shown
        .trim()
        .to_owned();
    let count = scenes.len();
    for scene in scenes.clone() {
        match desk.side {
            Side::Book => desk.structure.delete(scene),
            Side::Loose => desk.loose.delete(scene),
        }
    }
    let saying = Arc::new(move || match (count, named.as_str()) {
        (1, "") => speech::say("scene-trashed-unnamed"),
        (1, named) => speech::say_with("scene-trashed", &[("scene", named.into())]),
        (count, _) => speech::say_with("scenes-trashed", &[("count", count.into())]),
    });
    let undo = Answer {
        label: Arc::new(|| speech::say("toast-undo")),
        chosen: Arc::new(move || crate::writing::trashed::restore(desk, scenes.clone())),
    };
    let open = Answer {
        label: Arc::new(|| speech::say("toast-open-trash")),
        chosen: desk.open_trash.get_value(),
    };

    desk.toasts.tell_answerable(saying, vec![open, undo]);
}

/// The way to the project's trash, made as the view opens, as only then the router can be asked for it.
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

/// Takes scenes out of the trash again, as soon as they went in.
fn restore(desk: WritingDesk, scenes: Vec<SceneId>) {
    task::spawn_local(async move {
        for scene in scenes {
            if let Err(failure) = service::restore(TrashedKind::Scene, scene.as_str()).await {
                desk.problems.tell(failure);
            }
        }
    });
}
