use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::outline::model::SectionId;
use crate::writing::bringing_back::Landing;
use crate::writing::desk::WritingDesk;
use crate::writing::margin::{Edge, Marked, Menu};
use crate::writing::menus::margin_menu;
use crate::writing::menus::margin_menu::{Face, MarginMenu};
use crate::writing::walk::{Stop, Towards};

pub fn insertion(landing: Landing, desk: WritingDesk) -> impl IntoView {
    let marked = Marked::Gap(landing.clone());
    let section = landing.section.to_string();
    let after = landing.after.as_ref().map(ToString::to_string);
    let first_in = landing.after.is_none().then(|| landing.section.to_string());
    let below_a_scene = after.is_some();
    let landing = StoredValue::new(landing);

    html::div()
        .class("insertion")
        .class(("below-a-scene", below_a_scene))
        .class(("landing", move || {
            landing.with_value(|landing| desk.moving.lands_at(landing))
        }))
        .attr("data-section", section)
        .attr("data-after", after)
        .attr("data-first-in", first_in)
        .child((html::div().class("reach").child((
            rules(),
            MarginMenu::on("add-here", Face::SceneBreak, (marked, Menu::Adding), desk)
                .view(move || adding_here(landing, desk)),
        )),))
}

/// What may be added in a gap: a scene, a section where the gap ends one, a top-level section
/// where it ends the book in a nested one, and a scene brought back from outside the book.
fn adding_here(landing: StoredValue<Landing>, desk: WritingDesk) -> AnyView {
    let (ends_its_section, nested_at_the_end) = landing.with_value(|landing| {
        (
            ends_its_section(landing, desk),
            ends_the_book(landing, desk)
                && untrack(|| desk.structure.depth_of(&landing.section)) > 0,
        )
    });

    (
        margin_menu::item("menu-new-scene", false, move || {
            desk.margin.close();
            landing.with_value(|landing| begin_scene_at(landing, desk));
        }),
        ends_its_section.then(|| {
            margin_menu::item("menu-new-section", false, move || {
                desk.margin.close();
                landing.with_value(|landing| new_section_after_scenes_of(&landing.section, desk));
            })
        }),
        nested_at_the_end.then(|| {
            margin_menu::item("menu-new-top-level-section", false, move || {
                desk.margin.close();
                new_section_at_the_end(desk);
            })
        }),
        margin_menu::item("menu-bring-back", false, move || {
            desk.margin.bring_back_to(landing.get_value())
        }),
    )
        .into_any()
}

pub fn book_edge(edge: Edge, desk: WritingDesk) -> impl IntoView {
    html::div()
        .class(match edge {
            Edge::Start => "insertion book-start",
            Edge::End => "insertion book-end",
        })
        .child(
            html::div().class("reach").child((
                rules(),
                MarginMenu::on(
                    "add-here",
                    Face::SceneBreak,
                    (Marked::Edge(edge), Menu::Adding),
                    desk,
                )
                .view(move || {
                    margin_menu::item("menu-new-section", false, move || {
                        desk.margin.close();
                        match edge {
                            Edge::Start => desk.beginnings.new_section_at(None, None),
                            Edge::End => new_section_at_the_end(desk),
                        }
                    })
                    .into_any()
                }),
            )),
        )
}

fn ends_its_section(landing: &Landing, desk: WritingDesk) -> bool {
    landing.after.is_some()
        && untrack(|| desk.structure.scenes_of(&landing.section).last() == landing.after.as_ref())
}

fn ends_the_book(landing: &Landing, desk: WritingDesk) -> bool {
    ends_its_section(landing, desk)
        && untrack(|| desk.structure.last_section()).as_ref() == Some(&landing.section)
}

fn new_section_at_the_end(desk: WritingDesk) {
    desk.beginnings
        .new_section_at(None, untrack(|| desk.structure.top_level()).last().cloned());
}

fn new_section_after_scenes_of(section: &SectionId, desk: WritingDesk) {
    if untrack(|| desk.structure.has_children(section)) {
        desk.beginnings.new_section_at(Some(section.clone()), None);
    } else {
        desk.beginnings.new_section_at(
            untrack(|| desk.structure.parent_of(section)),
            Some(section.clone()),
        );
    }
}

fn begin_scene_at(landing: &Landing, desk: WritingDesk) {
    let section = &landing.section;

    match &landing.after {
        Some(scene) => desk.beginnings.start_pending_scene_after(scene),
        None => {
            if untrack(|| desk.structure.scenes_of(section).is_empty()) {
                desk.walk
                    .arrive(&Stop::Opening(section.clone()), Towards::After);
                return;
            }

            desk.beginnings.start_pending_scene_first_in(section);
        }
    }
}

fn rules() -> impl IntoView {
    (
        html::span().class("rule before"),
        html::span().class("rule after"),
    )
}
