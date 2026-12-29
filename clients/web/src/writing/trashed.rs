use std::sync::Arc;

use leptos::prelude::*;

use crate::scenes::model::SceneId;
use crate::speech;
use crate::trash::model::TrashedKind;
use crate::trash::told::WentIntoTheTrash;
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
    let ids = scenes
        .iter()
        .map(|scene| scene.as_str().to_owned())
        .collect();
    for scene in scenes {
        match desk.side {
            Side::Book => desk.structure.delete(scene),
            Side::Loose => desk.loose.delete(scene),
        }
    }

    crate::trash::told::tell(
        desk.toasts,
        WentIntoTheTrash {
            saying: Arc::new(move || match (count, named.as_str()) {
                (1, "") => speech::say("scene-trashed-unnamed"),
                (1, named) => speech::say_with("scene-trashed", &[("scene", named.into())]),
                (count, _) => speech::say_with("scenes-trashed", &[("count", count.into())]),
            }),
            kind: TrashedKind::Scene,
            ids,
            open_trash: desk.open_trash.get_value(),
            refused: desk.problems,
        },
    );
}
