use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev};
use leptos_router::hooks;

use crate::boards::card;
use crate::boards::handles::{Handles, Naming};
use crate::boards::model::{Placement, Spot};
use crate::boards::viewport::{NEARER, Viewport};
use crate::ideas::model::{Idea, IdeaId};
use crate::speech;

const ROOM_ABOVE: i64 = 42;
const BAR_GAP: i64 = 8;

pub fn actions(href: String, idea: Idea, at: Placement, handles: Handles) -> impl IntoView {
    let shown = idea.shown_as().to_owned();
    let idea = StoredValue::new((idea.id, shown));
    let alongside = move || {
        let seen = handles.viewport.get();
        let corner = seen.on_screen(at.spot);

        (corner, corner.y < ROOM_ABOVE, seen.tall(at.size))
    };

    html::div()
        .class("pinned-actions")
        .class(("below", move || alongside().1))
        .attr("role", "toolbar")
        .attr("aria-label", move || {
            idea.with_value(|(_, shown)| {
                speech::say_with("board-actions", &[("idea", shown.as_str().into())])
            })
        })
        .attr("style", move || {
            let (corner, cramped, tall) = alongside();
            let top = match cramped {
                true => corner.y + tall + BAR_GAP,
                false => corner.y - ROOM_ABOVE,
            };

            format!("left: {}px; top: {}px;", corner.x, top)
        })
        .on(ev::pointerdown, |event| event.stop_propagation())
        .child(crate::boards::chrome::deeds(href, idea, at, handles))
}

fn deeds(
    href: String,
    idea: StoredValue<(IdeaId, String)>,
    at: Placement,
    handles: Handles,
) -> impl IntoView {
    let opening = hooks::use_navigate();

    (
        handles.may_write.get_untracked().then(|| {
            deed(
                move || {
                    idea.with_value(|(_, shown)| {
                        speech::say_with("board-rename", &[("idea", shown.as_str().into())])
                    })
                },
                "\u{270e}",
                move || {
                    let (idea, was) = idea.get_value();
                    handles.naming.set(Some(Naming::Renaming { idea, at, was }));
                },
            )
        }),
        deed(
            move || {
                idea.with_value(|(_, shown)| {
                    speech::say_with("board-open", &[("idea", shown.as_str().into())])
                })
            },
            "\u{2197}",
            move || {
                opening(&href, Default::default());
            },
        ),
        handles.may_write.get_untracked().then(|| {
            deed(
                move || {
                    idea.with_value(|(_, shown)| {
                        speech::say_with("board-unpin", &[("idea", shown.as_str().into())])
                    })
                },
                "\u{00d7}",
                move || {
                    handles.board.unpin(idea.get_value().0);
                },
            )
        }),
    )
}

fn deed(
    what: impl Fn() -> String + Send + Sync + 'static,
    glyph: &'static str,
    done: impl Fn() + 'static,
) -> impl IntoView {
    html::button()
        .r#type("button")
        .attr("aria-label", what)
        .on(ev::click, move |event| {
            event.stop_propagation();
            done();
        })
        .child(glyph)
}

pub fn naming(held: Naming, handles: Handles) -> impl IntoView {
    let field = NodeRef::<html::Textarea>::new();
    let at = held.at();
    let asked = held.asked();
    let fresh = matches!(held, Naming::Capturing { .. });
    let was = held.was().to_owned();
    let typed = held.clone();

    Effect::new(move |_| {
        if let Some(field) = field.get() {
            let _ = field.focus();
            field.select();
        }
    });

    html::textarea()
        .class(match fresh {
            true => "pinned-rename fresh",
            false => "pinned-rename",
        })
        .attr("aria-label", asked)
        .attr("style", card::boxed(at))
        .node_ref(field)
        .prop("value", was)
        .on(ev::pointerdown, |event| event.stop_propagation())
        .on(ev::dblclick, |event| event.stop_propagation())
        .on(ev::keydown, move |event| {
            event.stop_propagation();

            match event.key().as_str() {
                "Enter" if !event.shift_key() => {
                    event.prevent_default();
                    settle(field, &typed, handles);
                }
                "Escape" => {
                    event.prevent_default();
                    handles.naming.set(None);
                }
                _ => {}
            }
        })
        .on(ev::focusout, move |_| settle(field, &held, handles))
}

fn settle(field: NodeRef<html::Textarea>, held: &Naming, handles: Handles) {
    if handles
        .naming
        .with_untracked(|open| !open.as_ref().is_some_and(|open| open.is(held)))
    {
        return;
    }
    handles.naming.set(None);

    let Some(written) = field.get_untracked().map(|field| field.value()) else {
        return;
    };

    match held {
        Naming::Renaming { idea, was, .. } => {
            if &written != was {
                handles.board.retitle(idea.clone(), written);
            }
        }
        Naming::Capturing { at } => {
            if !written.trim().is_empty() {
                handles.board.capture(written, *at);
            }
        }
    }
}

pub fn zooming(viewport: RwSignal<Viewport>, board: NodeRef<html::Section>) -> impl IntoView {
    html::div()
        .class("zooming")
        .attr("role", "toolbar")
        .attr("aria-label", speech::said("board-zoom"))
        .on(ev::pointerdown, |event| event.stop_propagation())
        .on(ev::wheel, |event| event.stop_propagation())
        .child((
            deed(speech::said("board-zoom-out"), "\u{2212}", move || {
                let middle = middle_of(board);
                viewport.update(|it| *it = it.zoomed(middle, 1.0 / NEARER));
            }),
            html::button()
                .r#type("button")
                .class("reading")
                .attr("aria-label", speech::said("board-zoom-reset"))
                .on(ev::click, move |event| {
                    event.stop_propagation();
                    let middle = middle_of(board);
                    viewport.update(|it| *it = it.unzoomed(middle));
                })
                .child(move || viewport.get().as_percent()),
            deed(speech::said("board-zoom-in"), "+", move || {
                let middle = middle_of(board);
                viewport.update(|it| *it = it.zoomed(middle, NEARER));
            }),
        ))
}

fn middle_of(board: NodeRef<html::Section>) -> Spot {
    board
        .get_untracked()
        .map(|it| {
            let edge = it.get_bounding_client_rect();

            Spot {
                x: (edge.width() / 2.0) as i64,
                y: (edge.height() / 2.0) as i64,
            }
        })
        .unwrap_or(Spot { x: 0, y: 0 })
}
