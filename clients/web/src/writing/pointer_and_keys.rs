use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Element, HtmlElement, KeyboardEvent, PointerEvent, ScrollIntoViewOptions, ScrollLogicalPosition,
};

use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;
use crate::scenes::prose::SyncConnection;
use crate::writing::desk::WritingDesk;
use crate::writing::history::Walking;
use crate::writing::menus;
use crate::writing::question;
use crate::writing::question::Question;
use crate::writing::viewport::SCENE_PLACE;
use crate::writing::walk::{Stop, Towards};

/// Follows the pointer and the keys on the whole window: choosing by dragging or by a shifted click,
/// carrying what is moved, letting go of the margin, copying, and the keys while writing or choosing.
pub(super) fn follow_the_pointer_and_the_keys(
    choosing_by_dragging: StoredValue<bool>,
    desk: WritingDesk,
) {
    let dragging_from = StoredValue::new(None::<Stop>);
    let pressing = window_event_listener(ev::pointerdown, move |event| {
        let pressed = (event.button() == 0)
            .then(|| stop_at(event.client_x(), event.client_y()))
            .flatten();
        if event.shift_key()
            && let Some(clicked) = pressed.clone()
            && reached_by_shift_click(clicked, desk)
        {
            event.prevent_default();
            return;
        }
        dragging_from.set_value(pressed);
    });
    let dragging = window_event_listener(ev::pointermove, move |event| {
        dragged(&event, dragging_from, choosing_by_dragging, desk);
    });
    let letting_go = window_event_listener(ev::pointerup, move |_| {
        if desk.moving.is_carrying() {
            desk.moving.put_down(desk);
            return;
        }
        if dragging_from.get_value().is_some() && desk.choosing.is_active() {
            drawn_again_after_the_browser(desk);
        }
        dragging_from.set_value(None);
        choosing_by_dragging.set_value(false);
    });
    let cancelled = window_event_listener(ev::pointercancel, move |_| {
        desk.moving.put_back();
        dragging_from.set_value(None);
        choosing_by_dragging.set_value(false);
    });
    let copying = window_event_listener(ev::copy, move |event| desk.copying.copied(&event));
    let typing = window_event_listener(ev::keydown, move |event| typed(&event, desk));
    on_cleanup(move || {
        pressing.remove();
        dragging.remove();
        letting_go.remove();
        cancelled.remove();
        copying.remove();
        typing.remove();
        desk.viewport.close();
        desk.connection.with_value(SyncConnection::close);
    });
}

/// The pointer moved: what is carried follows it, and a press dragged over another stop begins choosing.
fn dragged(
    event: &PointerEvent,
    dragging_from: StoredValue<Option<Stop>>,
    choosing_by_dragging: StoredValue<bool>,
    desk: WritingDesk,
) {
    if desk.moving.is_carrying() {
        desk.moving.carry_to(f64::from(event.client_y()));
        return;
    }
    let Some(from) = dragging_from.get_value() else {
        return;
    };
    let Some(over) = stop_at(event.client_x(), event.client_y()) else {
        return;
    };
    if !desk.choosing.is_active() {
        if over == from {
            return;
        }
        choosing_by_dragging.set_value(true);
        desk.choosing.begin_at(from);
        crate::writing::choosing::hand_the_keys_to_the_book();
    }
    desk.choosing.reach_to(over);
    drawn_again_after_the_browser(desk);
}

fn typed(event: &KeyboardEvent, desk: WritingDesk) {
    if desk.moving.is_carrying() {
        if event.key() == "Escape" {
            event.prevent_default();
            desk.moving.put_back();
        }
        return;
    }
    if let Some(walking) = walking_asked(event)
        && in_the_book(event)
    {
        event.prevent_default();
        crate::writing::pointer_and_keys::heading_saved(event);
        crate::writing::history::walk(desk, walking);
        return;
    }
    match desk.choosing.is_active() && !desk.margin.asking_untracked() {
        true => {
            if !event.default_prevented() {
                choosing(event, desk);
            }
        }
        false => writing(event, desk),
    }
}

/// Whether the keys ask to undo, with Ctrl+Z, or to redo, with Ctrl+Y or Ctrl+Shift+Z.
fn walking_asked(event: &KeyboardEvent) -> Option<Walking> {
    if !(event.ctrl_key() || event.meta_key()) || event.alt_key() {
        return None;
    }
    match (event.key().as_str(), event.shift_key()) {
        ("z" | "Z", false) => Some(Walking::Back),
        ("z" | "Z", true) | ("y" | "Y", false) => Some(Walking::Forth),
        _ => None,
    }
}

/// Whether a key pressed is meant for the book: in a scene's text, or nowhere one writes.
/// A field, a heading and a dialog keep the browser's own undo.
/// Leaves a heading the keys were pressed in, so what is written in it is saved as a step first.
fn heading_saved(event: &KeyboardEvent) {
    if let Some(heading) = event
        .target()
        .and_then(|target| target.dyn_into::<HtmlElement>().ok())
        .filter(|target| target.matches(".heading-row .heading").unwrap_or(false))
    {
        _ = heading.blur();
    }
}

fn in_the_book(event: &KeyboardEvent) -> bool {
    let Some(target) = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
    else {
        return true;
    };
    if target
        .closest(".ProseMirror, .heading-row .heading")
        .ok()
        .flatten()
        .is_some()
    {
        return true;
    }
    let editable = target
        .dyn_ref::<HtmlElement>()
        .is_some_and(HtmlElement::is_content_editable);
    let a_field = matches!(target.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT");
    let in_a_dialog = target
        .closest("dialog, [role=\"dialog\"]")
        .ok()
        .flatten()
        .is_some();

    !editable && !a_field && !in_a_dialog
}

fn writing(event: &KeyboardEvent, desk: WritingDesk) {
    match event.key().as_str() {
        "Escape" if question::may_be_left(desk) => desk.margin.return_to_writing(),
        "F10" if event.shift_key() => menus::open_menu_where_writing(event, desk),
        "F" | "f" if event.shift_key() && (event.ctrl_key() || event.meta_key()) => {
            event.prevent_default();
            desk.focus.toggle();
        }
        _ => {}
    }
}

fn choosing(event: &KeyboardEvent, desk: WritingDesk) {
    let selection = desk.choosing;
    let shifted = event.shift_key();
    let commanding = event.ctrl_key() || event.meta_key();

    match event.key().as_str() {
        "ArrowUp" | "ArrowDown" if shifted => {
            event.prevent_default();
            let towards = match event.key().as_str() {
                "ArrowUp" => Towards::Before,
                _ => Towards::After,
            };
            if let Some(reached) = selection.reach(towards) {
                bring_into_sight(&reached, desk);
            }
        }
        "a" | "A" if commanding => {
            event.prevent_default();
            selection.take_in_everything();
        }
        "Delete" | "Backspace" => {
            event.prevent_default();
            desk.margin
                .ask(removing(selection.in_reading_order(), desk));
        }
        "Escape" | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" => {
            event.prevent_default();
            if let Some(head) = selection.head() {
                selection.let_go();
                bring_into_sight(&head, desk);
                let back = match &head {
                    Stop::Scene(scene) => desk.editors.back_into(scene),
                    _ => false,
                };
                if !back && !desk.walk.arrive(&head, Towards::After) {
                    desk.walk.arrive_when_drawn(head);
                }
            }
        }
        _ => {}
    }
}

fn removing(chosen: Vec<Stop>, desk: WritingDesk) -> Question {
    let mut scenes = Vec::new();
    let mut sections = Vec::new();

    for stop in chosen {
        match stop {
            Stop::Scene(scene) => scenes.push(scene),
            Stop::Heading(section) | Stop::Opening(section) => {
                for within in untrack(|| desk.structure.sections_within(&section)) {
                    if !sections.contains(&within) {
                        sections.push(within);
                    }
                }
            }
        }
    }
    for section in &sections {
        for scene in untrack(|| desk.structure.scenes_of(section)) {
            if !scenes.contains(&scene) {
                scenes.push(scene);
            }
        }
    }

    Question::RemoveChosen { scenes, sections }
}

fn drawn(stop: &Stop) -> Option<Element> {
    let found = match stop {
        Stop::Scene(scene) => format!("[data-scene=\"{scene}\"]"),
        Stop::Heading(section) | Stop::Opening(section) => {
            format!(".heading-row[data-section=\"{section}\"] .heading")
        }
    };

    document().query_selector(&found).ok().flatten()
}

fn drawn_again_after_the_browser(desk: WritingDesk) {
    if let Some((first, last)) = untrack(|| desk.choosing.span()) {
        _ = request_animation_frame(move || shown_as_selected(&first, &last));
    }
}

fn reached_by_shift_click(clicked: Stop, desk: WritingDesk) -> bool {
    if !desk.choosing.is_active() {
        let Some(here) = where_the_cursor_is() else {
            return false;
        };
        if here == clicked {
            return false;
        }
        desk.choosing.begin_at(here);
        crate::writing::choosing::hand_the_keys_to_the_book();
    }
    desk.choosing.reach_to(clicked);

    true
}

fn where_the_cursor_is() -> Option<Stop> {
    let focused = document().active_element()?;

    if let Some(scene) = focused.closest("[data-scene]").ok().flatten() {
        return scene
            .get_attribute("data-scene")
            .map(|scene| Stop::Scene(SceneId::from(scene)));
    }

    focused
        .closest(".heading-row[data-section]")
        .ok()
        .flatten()?
        .get_attribute("data-section")
        .map(|section| Stop::Heading(SectionId::from(section)))
}

fn stop_at(x: i32, y: i32) -> Option<Stop> {
    let under = document().element_from_point(x as f32, y as f32)?;

    if let Some(scene) = under.closest("[data-scene]").ok().flatten() {
        return scene
            .get_attribute("data-scene")
            .map(|scene| Stop::Scene(SceneId::from(scene)));
    }

    under
        .closest(".heading-row[data-section]")
        .ok()
        .flatten()?
        .get_attribute("data-section")
        .map(|section| Stop::Heading(SectionId::from(section)))
}

pub(super) fn shown_as_selected(first: &Stop, last: &Stop) {
    let (Some(from), Some(to)) = (drawn(first), drawn(last)) else {
        return;
    };
    let (Ok(spanned), Ok(Some(shown))) = (document().create_range(), window().get_selection())
    else {
        return;
    };
    if spanned.set_start_before(&from).is_ok() && spanned.set_end_after(&to).is_ok() {
        _ = shown.remove_all_ranges();
        _ = shown.add_range(&spanned);
    }
}

fn bring_into_sight(stop: &Stop, desk: WritingDesk) {
    let place = match stop {
        Stop::Scene(scene) => {
            desk.viewport.bring_near(scene.clone());
            document()
                .query_selector(&format!("[{SCENE_PLACE}=\"{scene}\"]"))
                .ok()
                .flatten()
        }
        heading => drawn(heading),
    };
    if let Some(place) = place {
        let nearest = ScrollIntoViewOptions::new();
        nearest.set_block(ScrollLogicalPosition::Nearest);
        place.scroll_into_view_with_scroll_into_view_options(&nearest);
    }
}
