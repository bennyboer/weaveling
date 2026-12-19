use leptos::IntoView;
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks;
use wasm_bindgen::JsValue;

use crate::feedback::marks;
use crate::feedback::marks::MarksWhileWriting;
use crate::feedback::pending::PendingHere;
use crate::projects::open_project::OpenProject;
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::writing::book_view;
use crate::writing::bringing_back;
use crate::writing::contents;
use crate::writing::desk::WritingDesk;
use crate::writing::drawers;
use crate::writing::focus;
use crate::writing::going_back;
use crate::writing::image_choice;
use crate::writing::inspecting;
use crate::writing::marked_feedback::MarkedFeedback;
use crate::writing::placing;
use crate::writing::pointer_and_keys;
use crate::writing::question;
use crate::writing::quiet_note;
use crate::writing::settings_dialog;
use crate::writing::sharing;
use crate::writing::side::Side;
use crate::writing::status_note;
use crate::writing::typewriter;

/// The writing view of a project on one side, the book or the loose scenes:
/// the desk opened on it with all that goes on around it.
/// It lands on the scene the address follows, at the asset it asks for, if any.
pub fn of_project(
    project: String,
    following: Option<SceneId>,
    asset: Option<String>,
    side: Side,
) -> impl IntoView {
    let desk = WritingDesk::open(&route::project_id(&project), side);
    let pending = PendingHere::asked(route::project_id(&project));
    provide_context(pending);
    marks::marked_while_writing(pending);
    provide_context(MarksWhileWriting(marks::marks_shown(
        marks::KEPT_WHILE_WRITING,
    )));
    let open_project = expect_context::<OpenProject>();
    open_project.open(&route::project_id(&project));
    Effect::new(move || {
        if let Some(failure) = open_project.refused() {
            desk.problems.tell(failure);
        }
    });
    let project = StoredValue::new(project);
    land_where_asked(desk, project, following, asset);
    Effect::new(move || {
        if let Some((first, last)) = desk.choosing.span() {
            _ = request_animation_frame(move || pointer_and_keys::shown_as_selected(&first, &last));
        }
    });
    let choosing_by_dragging = StoredValue::new(false);
    pointer_and_keys::follow_the_pointer_and_the_keys(choosing_by_dragging, desk);
    quiet_note::told_quietly(desk);

    (
        focus::focus_line(desk),
        book_view::book_view(project, open_project, choosing_by_dragging, desk),
        question::asking(desk),
        bringing_back::bringing_back(desk),
        status_note::status_note(desk),
        inspecting::inspecting(desk, project.get_value()),
        (side == Side::Book).then(|| contents::contents(desk)),
        drawers::drawer_toggles(desk),
        going_back::going_back(desk),
        inspecting::ideas_to_choose(desk),
        settings_dialog::settings_dialog(desk),
        image_choice::dialog(desk),
        sharing::dialog(desk, project.get_value()),
        typewriter::typewriter_scrolling(desk),
        placing::placing(desk, project.get_value()),
        MarkedFeedback::in_project(route::project_id(&project.get_value()), pending, desk).view(),
    )
}

/// Once the desk is open, lands where the address asks: a scene on the other side moves the address there,
/// a scene on this side is landed on, and the address then drops the scene.
fn land_where_asked(
    desk: WritingDesk,
    project: StoredValue<String>,
    following: Option<SceneId>,
    asset: Option<String>,
) {
    let side = desk.side;
    let open = Memo::new(move |_| desk.structure.is_open());
    let navigate = hooks::use_navigate();

    Effect::new(move |landed: Option<bool>| {
        let ready = open.get() && (side == Side::Book || desk.loose.is_known());
        if landed == Some(true) || !ready {
            return landed.unwrap_or(false);
        }
        let elsewhere = following.clone().filter(|scene| {
            let in_the_book = untrack(|| desk.structure.holds(scene));

            match side {
                Side::Book => !in_the_book,
                Side::Loose => in_the_book,
            }
        });
        let project = project.get_value();
        match elsewhere {
            Some(scene) => navigate(
                &on_the_other_side(&project, side, &scene, asset.as_deref()),
                NavigateOptions {
                    replace: true,
                    ..Default::default()
                },
            ),
            None => {
                if following.is_some()
                    && let Ok(history) = window().history()
                {
                    let here = match side {
                        Side::Book => route::writing(&project),
                        Side::Loose => route::loose_scenes(&project),
                    };
                    let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&here));
                }
                untrack(|| desk.left_off.land(following.clone(), asset.clone()));
            }
        }

        true
    });
}

/// Where a scene asked for on one side is written on the other, at the asset asked for, if any.
fn on_the_other_side(project: &str, side: Side, scene: &SceneId, asset: Option<&str>) -> String {
    match (side, asset) {
        (Side::Book, None) => route::loose_scene_at(project, scene),
        (Side::Loose, None) => route::writing_at(project, scene),
        (Side::Book, Some(asset)) => route::loose_scene_at_asset(project, scene, asset),
        (Side::Loose, Some(asset)) => route::writing_at_asset(project, scene, asset),
    }
}
