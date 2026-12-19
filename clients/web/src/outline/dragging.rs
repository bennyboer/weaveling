use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::outline::model::{Attachment, SectionId};
use crate::outline::tree::OutlineTree;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Landing {
    Before(SectionId),
    Into(SectionId),
    After(SectionId),
}

pub(super) fn grip(section: StoredValue<SectionId>, tree: OutlineTree) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("grip")
        .attr("aria-label", move || {
            section.with_value(|section| {
                let title = tree.outline().title_of(section);

                speech::say_with(
                    "outline-move",
                    &[(
                        "section",
                        crate::outline::tree::shown_or_blank(&title).into(),
                    )],
                )
            })
        })
        .on(ev::pointerdown, move |event| {
            event.stop_propagation();
            crate::outline::dragging::capture(&event);
            tree.haul(section.get_value());
        })
        .on(ev::pointermove, move |event| {
            let Some(hauled) = tree.hauled() else {
                return;
            };

            tree.land_at(crate::outline::dragging::landing_at(
                event.client_x(),
                event.client_y(),
                &hauled,
                tree,
            ));
        })
        .on(ev::pointerup, move |_| tree.put_hauled_down())
        .on(ev::pointercancel, move |_| tree.let_go())
        .child(icons::mark(Icon::Grip))
}

/// Keeps the pointer on the button pressed, so it is followed while it leaves it.
fn capture(event: &ev::PointerEvent) {
    if let Some(under) = event
        .current_target()
        .and_then(|it| it.dyn_into::<HtmlElement>().ok())
    {
        let _ = under.set_pointer_capture(event.pointer_id());
    }
}

fn landing_at(x: i32, y: i32, section: &SectionId, tree: OutlineTree) -> Option<Landing> {
    let row = document()
        .element_from_point(x as f32, y as f32)?
        .closest("[data-section]")
        .ok()
        .flatten()?;
    let target = SectionId::from(row.get_attribute("data-section")?);

    if tree.outline().would_swallow(section, &target) {
        return None;
    }

    let edge = row.get_bounding_client_rect();
    let into = (f64::from(y) - edge.top()) / edge.height();

    if into < 0.28 {
        return Some(Landing::Before(target));
    }
    if into > 0.72 {
        return Some(Landing::After(target));
    }

    Some(Landing::Into(target))
}

pub(super) fn carried(attachment: Attachment, shown: String, tree: OutlineTree) -> impl IntoView {
    let marked = icons::mark(crate::outline::tree::icon_for(&attachment));
    let attachment = StoredValue::new(attachment);
    let named = StoredValue::new(shown);

    html::li().child(
        html::button()
            .r#type("button")
            .prop("disabled", move || !tree.may_write())
            .class(("carrying", move || {
                attachment.with_value(|attachment| tree.carries(attachment))
            }))
            .attr("aria-label", move || {
                named.with_value(|shown| {
                    speech::say_with("outline-place", &[("name", shown.as_str().into())])
                })
            })
            .on(ev::pointerdown, move |event| {
                crate::outline::dragging::capture(&event);
                tree.carry(attachment.get_value());
            })
            .on(ev::pointermove, move |event| {
                if tree.carries_anything() {
                    tree.carried_over(crate::outline::dragging::section_under(
                        event.client_x(),
                        event.client_y(),
                    ));
                }
            })
            .on(ev::pointerup, move |_| {
                tree.put_carried_down(attachment.get_value())
            })
            .child((marked, named.get_value())),
    )
}

fn section_under(x: i32, y: i32) -> Option<SectionId> {
    document()
        .element_from_point(x as f32, y as f32)?
        .closest("[data-section]")
        .ok()
        .flatten()
        .and_then(|row| row.get_attribute("data-section"))
        .map(SectionId::from)
}
