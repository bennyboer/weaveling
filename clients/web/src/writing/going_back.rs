use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::scenes::model::SceneId;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::viewport::SCENE_PLACE;

pub fn going_back(desk: WritingDesk) -> impl IntoView {
    let in_sight = RwSignal::new(None::<bool>);
    let look = move || {
        let seen = desk
            .left_off
            .offered_untracked()
            .is_some_and(|scene| is_in_sight(&scene));

        if in_sight.get_untracked() != Some(seen) {
            in_sight.set(Some(seen));
        }
    };

    Effect::new(move || {
        if desk.left_off.offered().is_some() {
            _ = request_animation_frame(look);
        }
    });
    let scrolling = window_event_listener(ev::scroll, move |_| look());
    let resizing = window_event_listener(ev::resize, move |_| look());
    on_cleanup(move || {
        scrolling.remove();
        resizing.remove();
    });

    move || {
        desk.left_off
            .offered()
            .filter(|_| in_sight.get() == Some(false))
            .map(|scene| {
                let named = move || {
                    let label = desk.labels.of_scene(&scene);

                    match label.shown.trim() {
                        "" => speech::say("scene-an-empty-one"),
                        _ => label.shown,
                    }
                };

                html::button()
                    .r#type("button")
                    .class("going-back")
                    .on(ev::click, move |_| desk.left_off.go_back())
                    .child((
                        icons::mark(Icon::Later),
                        html::span().child(speech::said("going-back")),
                        html::span().class("where").child(named),
                    ))
            })
    }
}

fn is_in_sight(scene: &SceneId) -> bool {
    let Ok(Some(place)) = document().query_selector(&format!("[{SCENE_PLACE}=\"{scene}\"]")) else {
        return false;
    };
    let shown = place.get_bounding_client_rect();
    let height = window()
        .inner_height()
        .ok()
        .and_then(|height| height.as_f64())
        .unwrap_or_default();

    shown.bottom() > 0.0 && shown.top() < height
}
