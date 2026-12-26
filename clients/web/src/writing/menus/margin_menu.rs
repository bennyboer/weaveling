use leptos::html::Div;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, KeyboardEvent};

use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::components::scene_break;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::margin::{Marked, Menu};

const OPENS_THE_MENU: &str = "Shift+F10";

#[derive(Clone, Copy)]
pub(super) enum Face {
    Icon(Icon),
    SceneBreak,
}

/// A menu in the margin, beside what it is marked on: a button that opens it, and its items once open.
/// Opened by the keys, it puts the focus on its first item; the arrows step through the items.
/// A click anywhere outside it closes it.
#[derive(Clone, Copy)]
pub(super) struct MarginMenu {
    named: &'static str,
    face: Face,
    marked: StoredValue<Marked>,
    kind: Menu,
    desk: WritingDesk,
    open: Memo<bool>,
    holder: NodeRef<Div>,
    menu: NodeRef<Div>,
}

impl MarginMenu {
    pub(super) fn on(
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
            holder: NodeRef::new(),
            menu: NodeRef::new(),
        };
        crate::shared::components::disclosure::closed_by_a_click_outside(
            move || {
                margin_menu
                    .holder
                    .try_get_untracked()
                    .flatten()
                    .map(Element::from)
                    .into_iter()
                    .collect()
            },
            move || {
                if margin_menu.open.try_get_untracked().unwrap_or(false) {
                    desk.margin.let_go();
                }
            },
        );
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

    pub(super) fn view(self, items: impl Fn() -> AnyView + Send + Sync + 'static) -> impl IntoView {
        html::div()
            .class("margin-actions")
            .node_ref(self.holder)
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
                    speech::say_with(
                        "menu-button-title",
                        &[
                            ("menu", speech::say(named).into()),
                            ("keys", speech::say("keys-shift-f10").into()),
                        ],
                    )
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

pub(super) fn item(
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

pub(super) fn keyed_item(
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
