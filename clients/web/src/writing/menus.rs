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
use crate::writing::desk::WritingDesk;
use crate::writing::heading;
use crate::writing::inspector::Inspected;
use crate::writing::margin::{Edge, Marked, Menu};
use crate::writing::question::Question;
use crate::writing::side::Side;
use crate::writing::walk::{Stop, Towards};

/// A flag beside a scene, or a section's heading, with comments not done yet on it, counting them;
/// it opens its feedback in the inspector. A section counts its own alone, as its scenes are flagged on their own.
fn feedback_flag(inspected: Inspected, desk: WritingDesk) -> impl IntoView {
    let not_done = use_context::<PendingHere>();
    let told = match inspected {
        Inspected::Scene(_) => "feedback-flag",
        Inspected::Section(_) => "feedback-flag-section",
    };
    let inspected = StoredValue::new(inspected);
    let counted = Memo::new(move |_| {
        not_done.map_or(0, |not_done| {
            inspected.with_value(|inspected| match inspected {
                Inspected::Scene(scene) => not_done.on_scene(scene),
                Inspected::Section(section) => not_done.on_section(section),
            })
        })
    });

    move || {
        let count = counted.get();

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
                    desk.inspector.follow(inspected.get_value());
                    desk.inspector.drawer().open();
                })
                .child((
                    icons::mark(Icon::Comment),
                    html::span().child(count.to_string()),
                ))
        })
    }
}

pub fn scene_margin(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let scene = StoredValue::new(scene);
    let renaming = Memo::new(move |_| scene.with_value(|scene| desk.margin.is_renaming(scene)));

    html::div().class("scene-margin").child((
        (desk.side == Side::Book).then(|| grip(scene, desk)),
        move || match renaming.get() {
            true => renaming_field(scene.get_value(), desk).into_any(),
            false => scene_label(scene.get_value(), desk).into_any(),
        },
        feedback_flag(Inspected::Scene(scene.get_value()), desk),
        MarginMenu::on(
            "scene-actions",
            Face::Icon(Icon::More),
            (Marked::Scene(scene.get_value()), Menu::Changing),
            desk,
        )
        .view(move || scene_actions(scene, desk)),
    ))
}

/// The grip a scene in the book is dragged by to move it.
fn grip(scene: StoredValue<SceneId>, desk: WritingDesk) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("menu-button grip")
        .attr("tabindex", "-1")
        .attr("aria-label", speech::said("move-scene"))
        .attr("title", speech::said("drag-to-move"))
        .on(ev::pointerdown, move |event| {
            event.prevent_default();
            desk.moving.pick_up(scene.get_value());
        })
        .child(icons::mark(Icon::Grip))
}

/// What may be done with a scene: renamed, taken out of the book or brought in, shared, deleted.
fn scene_actions(scene: StoredValue<SceneId>, desk: WritingDesk) -> AnyView {
    (
        item("menu-rename", false, move || {
            desk.margin.start_renaming(scene.get_value())
        }),
        match desk.side {
            Side::Book => item("menu-take-out", false, move || {
                desk.margin.close();
                desk.loose.include(vec![scene.get_value()]);
                desk.structure.take_out(scene.get_value());
            })
            .into_any(),
            Side::Loose => item("menu-bring-in", false, move || {
                desk.margin.place(scene.get_value())
            })
            .into_any(),
        },
        (desk.side == Side::Book).then(|| {
            item("menu-share-copy", false, move || {
                desk.margin.close();
                desk.sharing.ask(ChosenAtFirst::Scene(scene.get_value()));
            })
        }),
        item("menu-delete-scene", true, move || {
            desk.margin.ask(Question::DeleteScene(scene.get_value()))
        }),
    )
        .into_any()
}

pub fn section_margin(section: SectionId, depth: Memo<usize>, desk: WritingDesk) -> impl IntoView {
    let marked = Marked::Section(section.clone());
    let flagged = Inspected::Section(section.clone());
    let section = StoredValue::new(section);

    html::div()
        .class(move || format!("heading-margin level-{}", heading::level_of(depth.get())))
        .child((
            feedback_flag(flagged, desk),
            MarginMenu::on(
                "section-actions",
                Face::Icon(Icon::More),
                (marked, Menu::Changing),
                desk,
            )
            .view(move || section_actions(section, desk)),
        ))
}

/// What may be done with a section: nested or lifted where it may be, removed, shared.
fn section_actions(section: StoredValue<SectionId>, desk: WritingDesk) -> AnyView {
    let (nests, lifts) = section.with_value(|section| {
        (
            desk.structure.can_nest(section),
            desk.structure.can_lift(section),
        )
    });

    (
        nests.then(|| {
            keyed_item("menu-nest", ("Tab", "keys-tab"), move || {
                desk.margin.close();
                heading::nest(section.get_value(), desk);
            })
        }),
        lifts.then(|| {
            keyed_item("menu-lift", ("Shift+Tab", "keys-shift-tab"), move || {
                desk.margin.close();
                heading::lift(section.get_value(), desk);
            })
        }),
        item("menu-remove-section", false, move || {
            remove(section.get_value(), desk);
        }),
        item("menu-share-copy", false, move || {
            desk.margin.close();
            desk.sharing
                .ask(ChosenAtFirst::Section(section.get_value()));
        }),
    )
        .into_any()
}

/// Removes a section at once where it holds no scenes; otherwise asks what becomes of them.
fn remove(section: SectionId, desk: WritingDesk) {
    let holds_scenes = untrack(|| !desk.structure.scenes_of(&section).is_empty());
    if holds_scenes {
        desk.margin.ask(Question::RemoveSection(section));
    } else {
        desk.margin.close();
        desk.structure.remove(section);
    }
}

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
        item("menu-new-scene", false, move || {
            desk.margin.close();
            landing.with_value(|landing| begin_scene_at(landing, desk));
        }),
        ends_its_section.then(|| {
            item("menu-new-section", false, move || {
                desk.margin.close();
                landing.with_value(|landing| new_section_after_scenes_of(&landing.section, desk));
            })
        }),
        nested_at_the_end.then(|| {
            item("menu-new-top-level-section", false, move || {
                desk.margin.close();
                new_section_at_the_end(desk);
            })
        }),
        item("menu-bring-back", false, move || {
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
                    item("menu-new-section", false, move || {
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
        .new_section_at(None, desk.structure.top_level().last().cloned());
}

fn new_section_after_scenes_of(section: &SectionId, desk: WritingDesk) {
    if desk.structure.has_children(section) {
        desk.beginnings.new_section_at(Some(section.clone()), None);
    } else {
        desk.beginnings
            .new_section_at(desk.structure.parent_of(section), Some(section.clone()));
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

const OPENS_THE_MENU: &str = "Shift+F10";

#[derive(Clone, Copy)]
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

/// A menu in the margin, beside what it is marked on: a button that opens it, and its items once open.
/// Opened by the keys, it puts the focus on its first item; the arrows step through the items.
#[derive(Clone, Copy)]
struct MarginMenu {
    named: &'static str,
    face: Face,
    marked: StoredValue<Marked>,
    kind: Menu,
    desk: WritingDesk,
    open: Memo<bool>,
    menu: NodeRef<Div>,
}

impl MarginMenu {
    fn on(
        named: &'static str,
        face: Face,
        (marked, kind): (Marked, Menu),
        desk: WritingDesk,
    ) -> Self {
        let marked = StoredValue::new(marked);
        let margin_menu = Self {
            named,
            face,
            marked,
            kind,
            desk,
            open: Memo::new(move |_| marked.with_value(|marked| desk.margin.is_open(marked, kind))),
            menu: NodeRef::new(),
        };
        Effect::new(move || {
            if let Some(shown) = margin_menu.menu.get()
                && desk.margin.opened_by_keys()
            {
                focus(shown.first_element_child());
            }
        });

        margin_menu
    }

    /// The keys that open the menu where one is writing, on a menu that changes what it is marked on.
    fn opened_by(self) -> Option<&'static str> {
        matches!(self.kind, Menu::Changing).then_some(OPENS_THE_MENU)
    }

    fn view(self, items: impl Fn() -> AnyView + Send + Sync + 'static) -> impl IntoView {
        html::div()
            .class("margin-actions")
            .on(ev::click, |event| event.stop_propagation())
            .child((self.button(), move || {
                self.open.get().then(|| {
                    html::div()
                        .class("menu")
                        .role("menu")
                        .node_ref(self.menu)
                        .on(ev::keydown, step_through)
                        .child(items())
                })
            }))
    }

    fn button(self) -> impl IntoView {
        let (named, opened_by) = (self.named, self.opened_by());

        html::button()
            .class("menu-button")
            .class(("dotted", matches!(self.face, Face::Icon(Icon::More))))
            .class(("scene-break", matches!(self.face, Face::SceneBreak)))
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
            .attr("aria-expanded", move || self.open.get().to_string())
            .attr("tabindex", "-1")
            .on(ev::click, move |_| {
                self.desk.margin.toggle(self.marked.get_value(), self.kind)
            })
            .child(match self.face {
                Face::Icon(icon) => icons::mark(icon).into_any(),
                Face::SceneBreak => scene_break::diamonds().into_any(),
            })
    }
}

pub fn open_menu_where_writing(event: &KeyboardEvent, desk: WritingDesk) {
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
        desk.margin.open_from(marked, writing);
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

fn scene_label(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let label = Memo::new(move |_| desk.labels.of_scene(&scene));

    html::p()
        .class("scene-label")
        .class(("untitled", move || label.with(|label| !label.titled)))
        .child(move || label.with(|label| label.shown.clone()))
}

fn renaming_field(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let field: NodeRef<Input> = NodeRef::new();
    let placeholder = untrack(|| desk.labels.of_scene(&scene)).shown;
    let title = desk.labels.title_of(&scene);
    let scene = StoredValue::new(scene);
    Effect::new(move || {
        if let Some(shown) = field.get() {
            let _ = shown.focus();
            shown.select();
        }
    });
    let finish = move || {
        if scene.with_value(|scene| desk.margin.stop_renaming(scene))
            && let Some(shown) = field.get_untracked()
        {
            desk.labels
                .rename(scene.get_value(), shown.value().trim().to_owned());
            desk.margin.return_to_writing();
        }
    };

    html::input()
        .class("scene-label renaming")
        .attr("aria-label", speech::said("scene-title"))
        .attr("placeholder", placeholder)
        .prop("value", title)
        .node_ref(field)
        .on(ev::click, |event| event.stop_propagation())
        .on(ev::blur, move |_| finish())
        .on(ev::keydown, move |event| match event.key().as_str() {
            "Enter" => {
                event.prevent_default();
                finish();
            }
            "Escape" => {
                event.prevent_default();
                scene.with_value(|scene| desk.margin.stop_renaming(scene));
                desk.margin.return_to_writing();
            }
            _ => {}
        })
}
