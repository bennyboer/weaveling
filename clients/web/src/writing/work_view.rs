use leptos::html::Div;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use leptos_router::components::A;
use wasm_bindgen::JsCast;
use web_sys::{Element, FocusEvent};

use crate::outline::model::{Section, SectionId};
use crate::projects::open_project::OpenProject;
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::shared::components::scene_break;
use crate::speech;
use crate::writing::beginnings::Pending;
use crate::writing::bringing_back::Landing;
use crate::writing::desk::WritingDesk;
use crate::writing::formatting_toolbar;
use crate::writing::heading;
use crate::writing::inspector::Inspected;
use crate::writing::margin::Edge;
use crate::writing::menus;
use crate::writing::new_heading;
use crate::writing::opening;
use crate::writing::presence;
use crate::writing::scene_in_flow;
use crate::writing::scene_in_flow::SceneInFlow;
use crate::writing::section_shown::{Choice, SectionsToShow};
use crate::writing::side::Side;
use crate::writing::viewport::SCENE_PLACE;
use crate::writing::walk::Stop;

/// The article the work or the loose scenes are written in, set up as the author keeps it.
pub(super) fn work_view(
    project: StoredValue<String>,
    open_project: OpenProject,
    choosing_by_dragging: StoredValue<bool>,
    desk: WritingDesk,
) -> impl IntoView {
    let side = desk.side;
    let open = Memo::new(move |_| desk.structure.is_open());
    let unshaped = Memo::new(move |_| desk.structure.is_unshaped());
    crate::writing::work_view::tell_the_sections_to_show(desk);

    html::article()
        .class("writing")
        .attr("aria-label", speech::said("work"))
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
                Side::Work => (
                    unshaped.get().then(|| new_heading::first_heading(desk)),
                    open.get().then(|| work(desk)),
                )
                    .into_any(),
                Side::Loose => open.get().then(|| loose_side(desk)).into_any(),
            },
        ))
}

/// Tells the path which sections the work holds, so its step can offer each to show alone.
/// Once the view is left, the path is told there are none.
fn tell_the_sections_to_show(desk: WritingDesk) {
    let to_show = expect_context::<SectionsToShow>();

    Effect::new(move |_| {
        to_show.tell(
            desk.structure
                .sections()
                .into_iter()
                .map(|(depth, section)| Choice {
                    title: match section.title.trim() {
                        "" => speech::say("heading-untitled"),
                        _ => section.title,
                    },
                    section: section.section,
                    depth,
                })
                .collect(),
        );
    });
    on_cleanup(move || to_show.forget());
}

/// Something in the work took the focus: the offer to go back is let go, and what is written in is followed.
fn focused(event: &FocusEvent, choosing_by_dragging: StoredValue<bool>, desk: WritingDesk) {
    desk.left_off.let_go_of_the_offer();
    if !is_the_work_itself(event) {
        match choosing_by_dragging.get_value() {
            true => crate::writing::choosing::hand_the_keys_to_the_work(),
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

fn is_the_work_itself(event: &FocusEvent) -> bool {
    event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .is_some_and(|target| target.class_list().contains("writing"))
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

fn work(desk: WritingDesk) -> impl IntoView {
    let ends_in_a_scene = Memo::new(move |_| desk.structure.ends_in_a_scene());
    let begun = Memo::new(move |_| desk.structure.last_section().is_some());
    let at_the_edges = move || begun.get() && desk.walk.shown().section().is_none();

    view! {
        {move || at_the_edges().then(|| menus::work_edge(Edge::Start, desk))}
        <For
            each=move || desk.structure.sections_shown(desk.walk.shown().section().as_ref())
            key=|(_, section)| section.section.clone()
            let:((_, section))
        >
            {section_in_flow(section, desk)}
        </For>
        {move || (at_the_edges() && !ends_in_a_scene.get()).then(|| menus::work_edge(Edge::End, desk))}
    }
}

fn side_switch(project: String, desk: WritingDesk) -> impl IntoView {
    let work = route::writing(&project);
    let elsewhere = route::loose_scenes(&project);
    let loose = Memo::new(move |_| desk.loose.in_order().len());

    html::nav()
        .class("side-switch")
        .attr("aria-label", speech::said("writing-sides"))
        .child((
            view! {
                <A href=work exact=true>
                    {speech::said("writing-side-work")}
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
    let id = StoredValue::new(section.section.clone());
    let depth = Memo::new(move |_| id.with_value(|id| desk.structure.depth_of(id)));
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
                        let depth = untrack(|| desk.structure.depth_of(&after));

                        new_heading::pending_heading(after, depth, desk).into_any()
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
                formatting_toolbar::toolbar(scene.clone(), desk),
                desk.live_comments.beside_a_passage_in(scene.clone()),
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
