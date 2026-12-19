use fluent_bundle::FluentArgs;
use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::boards::carrying;
use crate::boards::carrying::{Carrying, EVERY_HANDLE, Held};
use crate::boards::handles::{Handles, Naming};
use crate::boards::model::{Placement, Spot};
use crate::ideas::model::{Idea, IdeaId};
use crate::speech;

/// An idea pinned on the board, where it lies: selected by a touch, carried and pulled by its grips,
/// nudged by the arrow keys, and renamed in place.
#[derive(Clone, Copy)]
pub struct PinnedCard {
    idea: StoredValue<IdeaId>,
    shown: StoredValue<String>,
    href: StoredValue<String>,
    at: Placement,
    handles: Handles,
}

impl PinnedCard {
    pub fn of(href: String, idea: Idea, at: Placement, handles: Handles) -> Self {
        Self {
            shown: StoredValue::new(idea.shown_as().to_owned()),
            idea: StoredValue::new(idea.id),
            href: StoredValue::new(href),
            at,
            handles,
        }
    }

    fn id(self) -> IdeaId {
        self.idea.get_value()
    }

    fn selected(self) -> bool {
        self.idea.with_value(|idea| {
            self.handles
                .selected
                .with(|held| held.as_ref() == Some(idea))
        })
    }

    fn carried(self) -> bool {
        self.idea.with_value(|idea| {
            self.handles
                .carrying
                .with(|held| held.as_ref().is_some_and(|held| &held.idea == idea))
        })
    }

    /// Where it is drawn: where it lands while carried, else where it lies.
    fn drawn_at(self) -> Placement {
        self.idea.with_value(|idea| {
            self.handles.carrying.with(|held| {
                match held.as_ref().filter(|held| &held.idea == idea) {
                    Some(held) => held.landing(),
                    None => self.at,
                }
            })
        })
    }

    fn select(self) {
        self.handles.selected.set(Some(self.id()));
    }

    /// Opens its name to be changed in place, where the author may write.
    fn rename(self) {
        self.handles.naming.set(Some(Naming::Renaming {
            idea: self.id(),
            at: self.at,
            was: self.shown.get_value(),
        }));
    }

    /// Renames it on Enter, or moves it a step on an arrow key, where the author may write.
    fn keyed(self, event: ev::KeyboardEvent) {
        if !self.handles.may_write.get_untracked() {
            return;
        }
        if event.key() == "Enter" {
            event.prevent_default();
            self.rename();

            return;
        }

        let Some(to) = carrying::nudge(&event.key(), event.shift_key(), self.at.spot) else {
            return;
        };
        event.prevent_default();

        self.handles.board.reshape(self.id(), Some(to), None);
    }

    pub fn view(self) -> impl IntoView {
        let shown = self.shown.get_value();
        let handles = self.handles;

        html::article()
            .class("pinned")
            .class(("selected", move || self.selected()))
            .class(("carried", move || self.carried()))
            .attr("tabindex", "0")
            .attr("aria-label", shown.clone())
            .attr("title", shown.clone())
            .attr("style", move || crate::boards::card::boxed(self.drawn_at()))
            .on(ev::pointerdown, move |event| {
                crate::boards::card::grab(Grabbing {
                    event: &event,
                    idea: self.id(),
                    held: Held::Whole,
                    at: self.at,
                    handles,
                });
            })
            .on(ev::pointermove, move |event| {
                crate::boards::card::carry(&event, handles)
            })
            .on(ev::pointerup, move |_| {
                crate::boards::card::drop_it(handles)
            })
            .on(ev::pointercancel, move |_| handles.carrying.set(None))
            .on(ev::focusin, move |_| self.select())
            .on(ev::dblclick, move |event| {
                event.stop_propagation();
                if handles.may_write.get_untracked() {
                    self.rename();
                }
            })
            .on(ev::keydown, move |event| self.keyed(event))
            .child((
                crate::boards::card::name(self.href.get_value(), shown),
                EVERY_HANDLE
                    .iter()
                    .map(|held| self.grip(*held))
                    .collect::<Vec<_>>(),
            ))
    }

    /// A grip on one of its sides or corners, which pulls that edge.
    fn grip(self, held: Held) -> impl IntoView {
        let handles = self.handles;
        let side = held.side();

        html::div()
            .class(format!("grip {side}"))
            .attr("role", "separator")
            .attr("aria-label", move || {
                self.shown
                    .with_value(|shown| crate::boards::card::say_about_side(shown, side))
            })
            .on(ev::pointerdown, move |event| {
                crate::boards::card::grab(Grabbing {
                    event: &event,
                    idea: self.id(),
                    held,
                    at: self.at,
                    handles,
                });
            })
            .on(ev::pointermove, move |event| {
                event.stop_propagation();
                crate::boards::card::carry(&event, handles);
            })
            .on(ev::pointerup, move |event| {
                event.stop_propagation();
                crate::boards::card::drop_it(handles);
            })
            .on(ev::pointercancel, move |event| {
                event.stop_propagation();
                handles.carrying.set(None);
            })
    }
}

/// A pointer that takes hold of a card: where on the card it holds it, and where the card lies.
struct Grabbing<'a> {
    event: &'a ev::PointerEvent,
    idea: IdeaId,
    held: Held,
    at: Placement,
    handles: Handles,
}

fn grab(grabbing: Grabbing<'_>) {
    let Grabbing {
        event,
        idea,
        held,
        at,
        handles,
    } = grabbing;
    event.stop_propagation();

    if let Some(under) = event
        .current_target()
        .and_then(|it| it.dyn_into::<HtmlElement>().ok())
    {
        let _ = under.focus();

        if held != Held::Whole {
            let _ = under.set_pointer_capture(event.pointer_id());
        }
    }

    handles.selected.set(Some(idea.clone()));
    if !handles.may_write.get_untracked() {
        return;
    }
    handles.carrying.set(Some(Carrying {
        idea,
        held,
        from: at,
        grabbed_at: on_screen(event),
        by: Spot { x: 0, y: 0 },
    }));
}

fn carry(event: &ev::PointerEvent, handles: Handles) {
    let Some(mut carried) = handles.carrying.get_untracked() else {
        return;
    };
    let already = carried.dragging();

    let now = on_screen(event);
    carried.by = handles.viewport.with_untracked(|it| {
        it.across(Spot {
            x: now.x - carried.grabbed_at.x,
            y: now.y - carried.grabbed_at.y,
        })
    });
    let now = carried.dragging();
    handles.carrying.set(Some(carried));

    if already || !now {
        return;
    }

    if let Some(under) = event
        .current_target()
        .and_then(|it| it.dyn_into::<HtmlElement>().ok())
    {
        let _ = under.set_pointer_capture(event.pointer_id());
    }
}

fn on_screen(event: &ev::PointerEvent) -> Spot {
    Spot {
        x: event.client_x() as i64,
        y: event.client_y() as i64,
    }
}

fn drop_it(handles: Handles) {
    let Some(carried) = handles.carrying.get_untracked() else {
        return;
    };
    let landed = carried.landing();

    if landed != carried.from {
        handles.board.reshape(
            carried.idea,
            (landed.spot != carried.from.spot).then_some(landed.spot),
            (landed.size != carried.from.size).then_some(landed.size),
        );
    }

    handles.carrying.set(None);
}

pub fn boxed(at: Placement) -> String {
    format!(
        "left: {}px; top: {}px; width: {}px; height: {}px;",
        at.spot.x, at.spot.y, at.size.width, at.size.height
    )
}

fn name(href: String, shown: String) -> impl IntoView {
    html::a()
        .href(href)
        .class("name")
        .attr("tabindex", "-1")
        .attr("draggable", "false")
        .on(ev::click, |event| {
            if !opening_elsewhere(&event) {
                event.prevent_default();
            }
        })
        .child(shown)
}

fn opening_elsewhere(event: &ev::MouseEvent) -> bool {
    event.ctrl_key() || event.meta_key() || event.shift_key()
}

fn say_about_side(shown: &str, side: &str) -> String {
    let mut args = FluentArgs::new();
    args.set("idea", shown.to_owned());
    args.set("side", side.to_owned());

    speech::say_with_args("board-resize", &args)
}
