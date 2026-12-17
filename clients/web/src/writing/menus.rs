use fluent_bundle::FluentArgs;
use leptos::html::{Div, Input};
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, KeyboardEvent};

use crate::feedback::pending::PendingHere;
use crate::icons;
use crate::icons::Icon;
use crate::outline::model::SectionId;
use crate::readings::sharing::ChosenAtFirst;
use crate::scene_break;
use crate::scenes::model::SceneId;
use crate::speech;
use crate::writing::bringing_back::Landing;
use crate::writing::heading;
use crate::writing::inspector::Inspected;
use crate::writing::margin::{Edge, Marked, Menu};
use crate::writing::question::Question;
use crate::writing::side::Side;
use crate::writing::walk::{Stop, Towards};
use crate::writing::write_view_state::WriteViewState;

/// A flag beside a scene, or a section's heading, with comments not done yet on it, counting them;
/// it opens its feedback in the inspector. A section counts its own alone, as its scenes are flagged on their own.
fn feedback_flag(inspected: Inspected, state: WriteViewState) -> impl IntoView {
    let not_done = use_context::<PendingHere>();
    let counted = {
        let inspected = inspected.clone();

        Memo::new(move |_| {
            not_done.map_or(0, |not_done| match &inspected {
                Inspected::Scene(scene) => not_done.on_scene(scene),
                Inspected::Section(section) => not_done.on_section(section),
            })
        })
    };
    let told = match inspected {
        Inspected::Scene(_) => "feedback-flag",
        Inspected::Section(_) => "feedback-flag-section",
    };

    move || {
        let count = counted.get();
        let inspected = inspected.clone();

        (count > 0).then(|| {
            let mut args = FluentArgs::new();
            args.set("count", count);
            let said = speech::say_with(told, &args);

            html::button()
                .r#type("button")
                .class("feedback-flag")
                .attr("aria-label", said.clone())
                .attr("title", said)
                .on(ev::click, move |_| {
                    state.inspector.follow(inspected.clone());
                    state.inspector.drawer().open();
                })
                .child((
                    icons::mark(Icon::Comment),
                    html::span().child(count.to_string()),
                ))
        })
    }
}

pub fn scene_margin(scene: SceneId, state: WriteViewState) -> impl IntoView {
    let marked = Marked::Scene(scene.clone());
    let renaming = Memo::new({
        let scene = scene.clone();

        move |_| state.margin.is_renaming(&scene)
    });
    let chosen = scene.clone();
    let carried = scene.clone();
    let flagged = scene.clone();

    html::div().class("scene-margin").child((
        (state.side == Side::Book).then(|| {
            html::button()
                .r#type("button")
                .class("menu-button grip")
                .attr("tabindex", "-1")
                .attr("aria-label", speech::said("move-scene"))
                .attr("title", speech::said("drag-to-move"))
                .on(ev::pointerdown, move |event| {
                    event.prevent_default();
                    state.moving.pick_up(carried.clone());
                })
                .child(icons::mark(Icon::Grip))
        }),
        move || {
            if renaming.get() {
                renaming_field(scene.clone(), state).into_any()
            } else {
                scene_label(scene.clone(), state).into_any()
            }
        },
        feedback_flag(Inspected::Scene(flagged), state),
        margin_menu(
            "scene-actions",
            Face::Icon(Icon::More),
            (marked, Menu::Changing),
            state,
            move || {
                let rename = chosen.clone();
                let take_out = chosen.clone();
                let delete = chosen.clone();
                let into_the_book = chosen.clone();
                let shared = chosen.clone();

                (
                    item("menu-rename", false, move || {
                        state.margin.start_renaming(rename.clone())
                    }),
                    match state.side {
                        Side::Book => item("menu-take-out", false, move || {
                            state.margin.close();
                            state.loose.include(vec![take_out.clone()]);
                            state.structure.take_out(take_out.clone());
                        })
                        .into_any(),
                        Side::Loose => item("menu-bring-in", false, move || {
                            state.margin.place(into_the_book.clone())
                        })
                        .into_any(),
                    },
                    (state.side == Side::Book).then(|| {
                        item("menu-share-copy", false, move || {
                            state.margin.close();
                            state.sharing.ask(ChosenAtFirst::Scene(shared.clone()));
                        })
                    }),
                    item("menu-delete-scene", true, move || {
                        state.margin.ask(Question::DeleteScene(delete.clone()))
                    }),
                )
                    .into_any()
            },
        ),
    ))
}

pub fn section_margin(
    section: SectionId,
    depth: Memo<usize>,
    state: WriteViewState,
) -> impl IntoView {
    let marked = Marked::Section(section.clone());
    let flagged = section.clone();

    html::div()
        .class(move || format!("heading-margin level-{}", heading::level_of(depth.get())))
        .child((
            feedback_flag(Inspected::Section(flagged), state),
            margin_menu(
                "section-actions",
                Face::Icon(Icon::More),
                (marked, Menu::Changing),
                state,
                move || {
                    let nested = section.clone();
                    let lifted = section.clone();
                    let removed = section.clone();
                    let shared = section.clone();

                    (
                        state.structure.can_nest(&section).then(|| {
                            keyed_item("menu-nest", ("Tab", "keys-tab"), move || {
                                state.margin.close();
                                heading::nest(nested.clone(), state);
                            })
                        }),
                        state.structure.can_lift(&section).then(|| {
                            keyed_item("menu-lift", ("Shift+Tab", "keys-shift-tab"), move || {
                                state.margin.close();
                                heading::lift(lifted.clone(), state);
                            })
                        }),
                        item("menu-remove-section", false, move || {
                            let holds_scenes =
                                untrack(|| !state.structure.scenes_of(&removed).is_empty());

                            if holds_scenes {
                                state.margin.ask(Question::RemoveSection(removed.clone()));
                            } else {
                                state.margin.close();
                                state.structure.remove(removed.clone());
                            }
                        }),
                        item("menu-share-copy", false, move || {
                            state.margin.close();
                            state.sharing.ask(ChosenAtFirst::Section(shared.clone()));
                        }),
                    )
                        .into_any()
                },
            ),
        ))
}

pub fn insertion(landing: Landing, state: WriteViewState) -> impl IntoView {
    let marked = Marked::Gap(landing.clone());
    let section = landing.section.to_string();
    let landing_here = landing.clone();
    let after = landing.after.as_ref().map(ToString::to_string);
    let first_in = landing.after.is_none().then(|| landing.section.to_string());

    let below_a_scene = after.is_some();

    html::div()
        .class("insertion")
        .class(("below-a-scene", below_a_scene))
        .class(("landing", move || state.moving.lands_at(&landing_here)))
        .attr("data-section", section)
        .attr("data-after", after)
        .attr("data-first-in", first_in)
        .child((html::div().class("reach").child((
            rules(),
            margin_menu(
                "add-here",
                Face::SceneBreak,
                (marked, Menu::Adding),
                state,
                move || {
                    let fresh = landing.clone();
                    let here = landing.clone();
                    let ending = landing.clone();
                    let nested_at_the_end = ends_the_book(&landing, state)
                        && untrack(|| state.structure.depth_of(&landing.section)) > 0;

                    (
                        item("menu-new-scene", false, move || {
                            state.margin.close();
                            begin_scene_at(&fresh, state);
                        }),
                        ends_its_section(&landing, state).then(|| {
                            item("menu-new-section", false, move || {
                                state.margin.close();
                                new_section_after_scenes_of(&ending.section, state);
                            })
                        }),
                        nested_at_the_end.then(|| {
                            item("menu-new-top-level-section", false, move || {
                                state.margin.close();
                                new_section_at_the_end(state);
                            })
                        }),
                        item("menu-bring-back", false, move || {
                            state.margin.bring_back_to(here.clone())
                        }),
                    )
                        .into_any()
                },
            ),
        )),))
}

pub fn book_edge(edge: Edge, state: WriteViewState) -> impl IntoView {
    html::div()
        .class(match edge {
            Edge::Start => "insertion book-start",
            Edge::End => "insertion book-end",
        })
        .child(html::div().class("reach").child((
            rules(),
            margin_menu(
                "add-here",
                Face::SceneBreak,
                (Marked::Edge(edge), Menu::Adding),
                state,
                move || {
                    item("menu-new-section", false, move || {
                        state.margin.close();
                        match edge {
                            Edge::Start => state.beginnings.new_section_at(None, None),
                            Edge::End => new_section_at_the_end(state),
                        }
                    })
                    .into_any()
                },
            ),
        )))
}

fn ends_its_section(landing: &Landing, state: WriteViewState) -> bool {
    landing.after.is_some()
        && untrack(|| state.structure.scenes_of(&landing.section).last() == landing.after.as_ref())
}

fn ends_the_book(landing: &Landing, state: WriteViewState) -> bool {
    ends_its_section(landing, state)
        && untrack(|| state.structure.last_section()).as_ref() == Some(&landing.section)
}

fn new_section_at_the_end(state: WriteViewState) {
    state
        .beginnings
        .new_section_at(None, state.structure.top_level().last().cloned());
}

fn new_section_after_scenes_of(section: &SectionId, state: WriteViewState) {
    if state.structure.has_children(section) {
        state.beginnings.new_section_at(Some(section.clone()), None);
    } else {
        state
            .beginnings
            .new_section_at(state.structure.parent_of(section), Some(section.clone()));
    }
}

fn begin_scene_at(landing: &Landing, state: WriteViewState) {
    let section = &landing.section;

    match &landing.after {
        Some(scene) => state.beginnings.start_pending_scene_after(scene),
        None => {
            if untrack(|| state.structure.scenes_of(section).is_empty()) {
                state
                    .walk
                    .arrive(&Stop::Opening(section.clone()), Towards::After);
                return;
            }

            state.beginnings.start_pending_scene_first_in(section);
        }
    }
}

const OPENS_THE_MENU: &str = "Shift+F10";

enum Face {
    Icon(Icon),
    SceneBreak,
}

fn rules() -> impl IntoView {
    (
        html::span().class("rule before"),
        html::span().class("rule after"),
    )
}

fn margin_menu(
    named: &'static str,
    face: Face,
    (marked, menu_kind): (Marked, Menu),
    state: WriteViewState,
    items: impl Fn() -> AnyView + Send + Sync + 'static,
) -> impl IntoView {
    let open = Memo::new({
        let marked = marked.clone();

        move |_| state.margin.is_open(&marked, menu_kind)
    });
    let menu: NodeRef<Div> = NodeRef::new();
    let opened_by = matches!(menu_kind, Menu::Changing).then_some(OPENS_THE_MENU);

    Effect::new(move || {
        if let Some(shown) = menu.get()
            && state.margin.opened_by_keys()
        {
            focus(shown.first_element_child());
        }
    });

    html::div()
        .class("margin-actions")
        .on(ev::click, |event| event.stop_propagation())
        .child((
            html::button()
                .class("menu-button")
                .class(("dotted", matches!(face, Face::Icon(Icon::More))))
                .class(("scene-break", matches!(face, Face::SceneBreak)))
                .attr("aria-label", speech::said(named))
                .attr("aria-keyshortcuts", opened_by)
                .attr("title", move || {
                    opened_by.map(|_| {
                        let mut args = FluentArgs::new();
                        args.set("menu", speech::say(named));
                        args.set("keys", speech::say("keys-shift-f10"));

                        speech::say_with("menu-button-title", &args)
                    })
                })
                .attr("aria-haspopup", "menu")
                .attr("aria-expanded", move || open.get().to_string())
                .attr("tabindex", "-1")
                .on(ev::click, move |_| {
                    state.margin.toggle(marked.clone(), menu_kind)
                })
                .child(match face {
                    Face::Icon(icon) => icons::mark(icon).into_any(),
                    Face::SceneBreak => scene_break::diamonds().into_any(),
                }),
            move || {
                open.get().then(|| {
                    html::div()
                        .class("menu")
                        .role("menu")
                        .node_ref(menu)
                        .on(ev::keydown, step_through)
                        .child(items())
                })
            },
        ))
}

pub fn open_menu_where_writing(event: &KeyboardEvent, state: WriteViewState) {
    let Some(writing) = document()
        .active_element()
        .and_then(|at| at.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    let in_scene = writing.closest("[data-scene]").ok().flatten();
    let in_heading = writing.closest(".heading-row").ok().flatten();
    let marked = match (in_scene, in_heading) {
        (Some(scene), _) => scene
            .get_attribute("data-scene")
            .map(|id| Marked::Scene(SceneId::from(id))),
        (None, Some(heading)) => heading
            .get_attribute("data-section")
            .map(|id| Marked::Section(SectionId::from(id))),
        (None, None) => None,
    };

    if let Some(marked) = marked {
        event.prevent_default();
        state.margin.open_from(marked, writing);
    }
}

fn step_through(event: KeyboardEvent) {
    let Some(at) = document().active_element() else {
        return;
    };
    let next = match event.key().as_str() {
        "ArrowDown" => at.next_element_sibling(),
        "ArrowUp" => at.previous_element_sibling(),
        _ => return,
    };

    event.prevent_default();
    focus(next);
}

fn focus(chosen: Option<Element>) {
    if let Some(chosen) = chosen.and_then(|chosen| chosen.dyn_into::<HtmlElement>().ok()) {
        let _ = chosen.focus();
    }
}

fn item(
    named: &'static str,
    danger: bool,
    chosen: impl Fn() + Send + Sync + 'static,
) -> impl IntoView {
    html::button()
        .role("menuitem")
        .class(("danger", danger))
        .on(ev::click, move |_| chosen())
        .child(speech::said(named))
}

fn keyed_item(
    named: &'static str,
    (keys, shown): (&'static str, &'static str),
    chosen: impl Fn() + Send + Sync + 'static,
) -> impl IntoView {
    html::button()
        .role("menuitem")
        .attr("aria-keyshortcuts", keys)
        .on(ev::click, move |_| chosen())
        .child((
            speech::said(named),
            html::kbd()
                .attr("aria-hidden", "true")
                .child(speech::said(shown)),
        ))
}

fn scene_label(scene: SceneId, state: WriteViewState) -> impl IntoView {
    let label = Memo::new(move |_| state.labels.of_scene(&scene));

    html::p()
        .class("scene-label")
        .class(("untitled", move || label.with(|label| !label.titled)))
        .child(move || label.with(|label| label.shown.clone()))
}

fn renaming_field(scene: SceneId, state: WriteViewState) -> impl IntoView {
    let field: NodeRef<Input> = NodeRef::new();
    let placeholder = untrack(|| state.labels.of_scene(&scene)).shown;

    Effect::new(move || {
        if let Some(shown) = field.get() {
            let _ = shown.focus();
            shown.select();
        }
    });

    let finish = {
        let scene = scene.clone();

        move || {
            if state.margin.stop_renaming(&scene)
                && let Some(shown) = field.get_untracked()
            {
                state
                    .labels
                    .rename(scene.clone(), shown.value().trim().to_owned());
                state.margin.return_to_writing();
            }
        }
    };

    html::input()
        .class("scene-label renaming")
        .attr("aria-label", speech::said("scene-title"))
        .attr("placeholder", placeholder)
        .prop("value", state.labels.title_of(&scene))
        .node_ref(field)
        .on(ev::click, |event| event.stop_propagation())
        .on(ev::blur, {
            let finish = finish.clone();

            move |_| finish()
        })
        .on(ev::keydown, move |event| match event.key().as_str() {
            "Enter" => {
                event.prevent_default();
                finish();
            }
            "Escape" => {
                event.prevent_default();
                state.margin.stop_renaming(&scene);
                state.margin.return_to_writing();
            }
            _ => {}
        })
}
