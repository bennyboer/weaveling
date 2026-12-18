use leptos::html::Div;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use leptos_router::NavigateOptions;
use leptos_router::components::A;
use leptos_router::hooks;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Element, FocusEvent, KeyboardEvent, PointerEvent, ScrollIntoViewOptions, ScrollLogicalPosition,
};

use crate::feedback::marks;
use crate::feedback::marks::MarksWhileWriting;
use crate::feedback::pending::PendingHere;
use crate::outline::model::{Section, SectionId};
use crate::projects::open_project::OpenProject;
use crate::route;
use crate::scene_break;
use crate::scenes::model::SceneId;
use crate::scenes::prose::SyncConnection;
use crate::speech;
use crate::writing::beginnings::Pending;
use crate::writing::bringing_back;
use crate::writing::bringing_back::Landing;
use crate::writing::contents;
use crate::writing::desk::WritingDesk;
use crate::writing::drawers;
use crate::writing::focus;
use crate::writing::formatting;
use crate::writing::going_back;
use crate::writing::heading;
use crate::writing::image_choice;
use crate::writing::inspecting;
use crate::writing::inspector::Inspected;
use crate::writing::margin::Edge;
use crate::writing::marked_feedback::MarkedFeedback;
use crate::writing::menus;
use crate::writing::opening;
use crate::writing::placing;
use crate::writing::presence;
use crate::writing::question;
use crate::writing::question::Question;
use crate::writing::quiet_note;
use crate::writing::scene_in_flow;
use crate::writing::scene_in_flow::SceneInFlow;
use crate::writing::settings_dialog;
use crate::writing::sharing;
use crate::writing::side::Side;
use crate::writing::status_note;
use crate::writing::typewriter;
use crate::writing::viewport::SCENE_PLACE;
use crate::writing::walk::{Stop, Towards};

#[component]
pub fn WriteView(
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
            _ = request_animation_frame(move || shown_as_selected(&first, &last));
        }
    });
    let choosing_by_dragging = StoredValue::new(false);
    follow_the_pointer_and_the_keys(choosing_by_dragging, desk);
    quiet_note::told_quietly(desk);

    (
        focus::focus_line(desk),
        book_view(project, open_project, choosing_by_dragging, desk),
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

/// Follows the pointer and the keys on the whole window: choosing by dragging or by a shifted click,
/// carrying what is moved, letting go of the margin, copying, and the keys while writing or choosing.
fn follow_the_pointer_and_the_keys(choosing_by_dragging: StoredValue<bool>, desk: WritingDesk) {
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
            desk.moving.put_down();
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
    let clicking = window_event_listener(ev::click, move |_| desk.margin.let_go());
    let copying = window_event_listener(ev::copy, move |event| desk.copying.copied(&event));
    let typing = window_event_listener(ev::keydown, move |event| typed(&event, desk));
    on_cleanup(move || {
        clicking.remove();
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
    match desk.choosing.is_active() && !desk.margin.asking_untracked() {
        true => {
            if !event.default_prevented() {
                choosing(event, desk);
            }
        }
        false => writing(event, desk),
    }
}

/// The article the book or the loose scenes are written in, set up as the author keeps it.
fn book_view(
    project: StoredValue<String>,
    open_project: OpenProject,
    choosing_by_dragging: StoredValue<bool>,
    desk: WritingDesk,
) -> impl IntoView {
    let side = desk.side;
    let open = Memo::new(move |_| desk.structure.is_open());
    let unshaped = Memo::new(move |_| desk.structure.is_unshaped());

    html::article()
        .class("writing")
        .attr("aria-label", speech::said("book"))
        .style(("--empty-scene", move || {
            as_css_text(&speech::say("scene-invitation"))
        }))
        .attr("tabindex", "-1")
        .attr("lang", move || open_project.language())
        .attr("spellcheck", move || {
            desk.settings.checks_spelling().to_string()
        })
        .class(("justified", move || desk.settings.justifies()))
        .attr("data-text-size", move || desk.set_up.text_size())
        .attr("data-font", move || desk.set_up.font())
        .attr("data-line-width", move || desk.set_up.line_width())
        .attr("data-line-spacing", move || desk.set_up.line_spacing())
        .class(("typewriter", move || {
            desk.settings.scrolls_like_a_typewriter()
        }))
        .on(ev::focusin, move |event| {
            focused(&event, choosing_by_dragging, desk);
        })
        .child((
            desk.problems.shown(),
            move || {
                let anything_outside = !desk.loose.in_order().is_empty();

                (side == Side::Loose || anything_outside)
                    .then(|| side_switch(project.get_value(), desk))
            },
            move || match side {
                Side::Book => (
                    unshaped.get().then(|| heading::first_heading(desk)),
                    open.get().then(|| book(desk)),
                )
                    .into_any(),
                Side::Loose => open.get().then(|| loose_side(desk)).into_any(),
            },
        ))
}

/// Something in the book took the focus: the offer to go back is let go, and what is written in is followed.
fn focused(event: &FocusEvent, choosing_by_dragging: StoredValue<bool>, desk: WritingDesk) {
    desk.left_off.let_go_of_the_offer();
    if !is_the_book_itself(event) {
        match choosing_by_dragging.get_value() {
            true => crate::writing::choosing::hand_the_keys_to_the_book(),
            false => desk.choosing.let_go(),
        }
    }
    if let Some(section) = section_around(event) {
        desk.writing_in.moved_to(section);
    }
    if let Some(scene) = scene_around(event) {
        desk.writing_in.wrote_in(Some(scene.clone()));
        desk.inspector.follow(Inspected::Scene(scene));
    } else {
        desk.writing_in.wrote_in(None);
        if let Some(section) = heading_of(event) {
            desk.inspector.follow(Inspected::Section(section));
        }
    }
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
                for within in desk.structure.sections_within(&section) {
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

fn is_the_book_itself(event: &FocusEvent) -> bool {
    event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .is_some_and(|target| target.class_list().contains("writing"))
}

fn shown_as_selected(first: &Stop, last: &Stop) {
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

fn scene_around(event: &FocusEvent) -> Option<SceneId> {
    event
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .closest("[data-scene]")
        .ok()??
        .get_attribute("data-scene")
        .map(SceneId::from)
}

fn heading_of(event: &FocusEvent) -> Option<SectionId> {
    event
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .closest(".heading-row[data-section]")
        .ok()??
        .get_attribute("data-section")
        .map(SectionId::from)
}

fn section_around(event: &FocusEvent) -> Option<SectionId> {
    event
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .closest("[data-section]")
        .ok()??
        .get_attribute("data-section")
        .map(SectionId::from)
}

fn book(desk: WritingDesk) -> impl IntoView {
    let ends_in_a_scene = Memo::new(move |_| desk.structure.ends_in_a_scene());
    let begun = Memo::new(move |_| desk.structure.last_section().is_some());

    view! {
        {move || begun.get().then(|| menus::book_edge(Edge::Start, desk))}
        <For
            each=move || desk.structure.sections()
            key=|(_, section)| section.id.clone()
            let:((_, section))
        >
            {section_in_flow(section, desk)}
        </For>
        {move || (begun.get() && !ends_in_a_scene.get()).then(|| menus::book_edge(Edge::End, desk))}
    }
}

fn side_switch(project: String, desk: WritingDesk) -> impl IntoView {
    let book = route::writing(&project);
    let elsewhere = route::loose_scenes(&project);
    let loose = Memo::new(move |_| desk.loose.in_order().len());

    html::nav()
        .class("side-switch")
        .attr("aria-label", speech::said("writing-sides"))
        .child((
            view! {
                <A href=book exact=true>
                    {speech::said("writing-side-book")}
                </A>
            },
            view! {
                <A href=elsewhere exact=true>
                    {speech::said("writing-side-loose")}
                    <span class="tally">{move || loose.get()}</span>
                </A>
            },
        ))
}

fn loose_side(desk: WritingDesk) -> impl IntoView {
    let none = Memo::new(move |_| desk.loose.in_order().is_empty());

    view! {
        {move || {
            none.get()
                .then(|| html::p().class("every-scene-placed").child(speech::said("writing-every-scene-placed")))
        }}
        <For
            each=move || desk.loose.in_order()
            key=|scene| scene.clone()
            let:scene
        >
            {scene_slot(None, scene, desk)}
        </For>
    }
}

fn section_in_flow(section: Section, desk: WritingDesk) -> impl IntoView {
    let id = StoredValue::new(section.id.clone());
    let depth = Memo::new(move |_| id.with_value(|id| desk.structure.depth_in_book(id)));
    let empty = Memo::new(move |_| id.with_value(|id| desk.structure.scenes_of(id).is_empty()));
    let below = Memo::new(move |_| id.with_value(|id| desk.beginnings.pending_section_below(id)));

    html::section()
        .class("in-flow")
        .attr("data-section", id.get_value().to_string())
        .child((
            html::div()
                .class("heading-row")
                .attr("data-section", id.get_value().to_string())
                .child((
                    heading::section_heading(depth, section, desk),
                    menus::section_margin(id.get_value(), depth, desk),
                )),
            html::div()
                .class("scenes")
                .child(scenes_of(id.get_value(), desk)),
            move || {
                (empty.get() || id.with_value(|id| desk.beginnings.hands_over(id)))
                    .then(|| opening::opening(id.get_value(), desk))
            },
            move || {
                below.get().map(|pending| match pending {
                    Pending::Section { after } => {
                        let depth = desk.structure.depth_of(&after);

                        heading::pending_heading(after, depth, desk).into_any()
                    }
                    Pending::Scene { .. } => ().into_any(),
                })
            },
        ))
}

fn scenes_of(section: SectionId, desk: WritingDesk) -> impl IntoView {
    let section = StoredValue::new(section);
    let first = Landing {
        section: section.get_value(),
        after: None,
    };
    let first_wanted = Memo::new(move |_| {
        section.with_value(|section| desk.beginnings.pending_scene_first_in(section))
    });

    view! {
        {menus::insertion(first, desk)}
        {move || first_wanted.get().then(|| opening::pending_first_scene(section.get_value(), desk))}
        <For
            each=move || section.with_value(|section| desk.structure.scenes_of(section))
            key=|scene| scene.clone()
            let:scene
        >
            {scene_slot(Some(section.get_value()), scene, desk)}
        </For>
    }
}

fn scene_slot(section: Option<SectionId>, scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let place: NodeRef<Div> = NodeRef::new();
    let near = desk.viewport.watched(scene.clone(), place);
    let shown = StoredValue::new(scene.clone());

    html::div()
        .class("scene-slot")
        .class(("waiting", move || !near.get()))
        .class(("chosen", move || {
            desk.choosing.holds(&Stop::Scene(shown.get_value()))
        }))
        .class(("carried", move || {
            shown.with_value(|scene| desk.moving.carries(scene))
        }))
        .attr(SCENE_PLACE, scene.to_string())
        .node_ref(place)
        .child(move || match near.get() {
            false => scene_in_flow::waiting_scene(shown.get_value(), desk).into_any(),
            true => scene_row(section.clone(), shown.get_value(), desk).into_any(),
        })
}

/// A scene as it is written, with its margin, who is in it and its toolbar, and what may follow it.
fn scene_row(section: Option<SectionId>, scene: SceneId, desk: WritingDesk) -> impl IntoView {
    (
        html::div()
            .class("scene-row")
            .attr("data-scene-row", scene.to_string())
            .child((
                menus::scene_margin(scene.clone(), desk),
                presence::shown(scene.clone(), desk.presence),
                formatting::toolbar(scene.clone(), desk),
                SceneInFlow::of(scene.clone(), desk).view(),
            )),
        section.map(|section| {
            (
                pending_after(section.clone(), scene.clone(), desk),
                menus::insertion(
                    Landing {
                        section,
                        after: Some(scene),
                    },
                    desk,
                ),
            )
        }),
    )
}

fn pending_after(section: SectionId, scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let place = StoredValue::new((section, scene));
    let wanted = Memo::new(move |_| {
        place.with_value(|(_, scene)| desk.beginnings.pending_scene_after(scene).is_some())
    });

    move || {
        wanted.get().then(|| {
            let (section, scene) = place.get_value();

            (
                html::div()
                    .class("pending-gap")
                    .child(scene_break::diamonds()),
                opening::pending_scene(section, scene, desk),
            )
        })
    }
}

fn as_css_text(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_for_css_keeps_its_quotes_and_backslashes_inside() {
        // expect: a plain text is quoted
        assert_eq!(as_css_text("An empty scene"), "\"An empty scene\"");
        // and: the quotes and backslashes in it are escaped
        assert_eq!(
            as_css_text("a \"quiet\" one\\"),
            "\"a \\\"quiet\\\" one\\\\\""
        );
    }
}
