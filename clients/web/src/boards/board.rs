use std::collections::HashMap;

use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::boards::card::PinnedCard;
use crate::boards::carrying;
use crate::boards::carrying::CARD;
use crate::boards::carrying::Carrying;
use crate::boards::chrome;
use crate::boards::handles::{Handles, Naming};
use crate::boards::model::{Placement, Size, Spot};
use crate::boards::open_board::OpenBoard;
use crate::boards::viewport::{NEARER, Viewport};
use crate::ideas::idea_inspector::IdeaInspector;
use crate::ideas::model::{Idea, IdeaId};
use crate::members::roles::Roles;
use crate::shared::browser::route;
use crate::shared::components::tray;
use crate::speech;

const DOTS: i64 = 20;

/// The board of the project named by its address: the ideas pinned on it, and beside it the
/// inspector of the idea selected and the ideas waiting to be pinned.
pub fn of_project(project: String) -> impl IntoView {
    let board = OpenBoard::of_project(&route::project_id(&project));
    let selected = RwSignal::new(None::<IdeaId>);
    let roles = expect_context::<Roles>();
    let project = Memo::new(move |_| project.clone());
    let may_write = Memo::new(move |_| project.with(|project| roles.may_write(project)));
    let handles = Handles {
        viewport: RwSignal::new(Viewport::RESTING),
        carrying: RwSignal::new(None::<Carrying>),
        selected,
        naming: RwSignal::new(None::<Naming>),
        board,
        may_write,
    };
    let inspector = IdeaInspector::among(project, selected.into(), board.ideas());

    html::section()
        .class("board")
        .class(("reading", move || !may_write.get()))
        .child((
            board.problem().shown_to_dismiss(),
            tray::laid_out(
                Corkboard::of(project.get_untracked(), handles)
                    .view()
                    .into_any(),
                kept(handles, inspector).into_any(),
                move || not_on_it(board),
            ),
        ))
}

fn not_on_it(board: OpenBoard) -> String {
    speech::say_with(
        "board-not-on-it",
        &[("count", board.unpinned().len().to_string().into())],
    )
}

/// Beside the board: the inspector of the idea selected, and the ideas waiting to be pinned.
fn kept(handles: Handles, inspector: IdeaInspector) -> impl IntoView {
    let board = handles.board;

    (
        inspector.docked(),
        html::p().class("tally").child(move || not_on_it(board)),
        html::ul()
            .class("waiting")
            .attr("aria-label", speech::said("board-waiting"))
            .child(move || {
                board
                    .unpinned()
                    .into_iter()
                    .map(|idea| pinnable(idea, handles))
                    .collect::<Vec<_>>()
            }),
        move || {
            (board.ready() && board.unpinned().is_empty()).then(|| {
                html::p()
                    .class("empty")
                    .child(speech::said("board-every-idea-pinned"))
            })
        },
        html::p()
            .class("how")
            .child(speech::said("board-how-to-pin")),
    )
}

/// The surface the ideas are pinned on: panned by a finger or the pointer, pinched or wheeled nearer,
/// and a new idea asked for where it is double-clicked; the idea chosen shows its actions.
#[derive(Clone, Copy)]
struct Corkboard {
    project: StoredValue<String>,
    handles: Handles,
    surface: NodeRef<html::Section>,
    panning: RwSignal<bool>,
    /// Where each finger on the board touches it, by the pointer it is.
    touching: StoredValue<HashMap<i32, Spot>>,
}

impl Corkboard {
    fn of(project: String, handles: Handles) -> Self {
        Self {
            project: StoredValue::new(project),
            handles,
            surface: NodeRef::new(),
            panning: RwSignal::new(false),
            touching: StoredValue::new(HashMap::new()),
        }
    }

    /// The idea selected and where it lies, unless one is being dragged.
    fn chosen(self) -> Option<(Idea, Placement)> {
        let handles = self.handles;
        if handles
            .carrying
            .with(|held| held.as_ref().is_some_and(Carrying::dragging))
        {
            return None;
        }
        let held = handles.selected.get()?;

        handles
            .board
            .pinned()
            .into_iter()
            .find(|(idea, _)| idea.id == held)
    }

    /// The address of an idea's own page.
    fn page_of(self, idea: &Idea) -> String {
        self.project
            .with_value(|project| route::idea(project, &idea.id, &idea.title))
    }

    /// A finger put down; with a second one the board is pinched, and nothing is carried.
    fn touched(self, event: ev::PointerEvent) {
        let Some(at) = pointed_at(&event) else {
            return;
        };
        self.touching
            .update_value(|fingers| _ = fingers.insert(event.pointer_id(), at));
        if self.touching.with_value(|fingers| fingers.len() >= 2) {
            event.stop_propagation();
            self.handles.carrying.set(None);
        }
    }

    /// A finger moved: with two down the board is pinched, with one it is panned.
    fn moved(self, event: ev::PointerEvent) {
        let Some(now) = pointed_at(&event) else {
            return;
        };
        let finger = event.pointer_id();
        let (before, other, down) = self.touching.with_value(|fingers| {
            let other = fingers
                .iter()
                .find(|(held, _)| **held != finger)
                .map(|(_, at)| *at);

            (fingers.get(&finger).copied(), other, fingers.len())
        });
        let Some(before) = before else {
            return;
        };
        self.touching
            .update_value(|fingers| _ = fingers.insert(finger, now));
        let viewport = self.handles.viewport;

        match other {
            Some(other) => {
                if down == 2 {
                    viewport.update(|it| *it = it.pinched((before, other), (now, other)));
                }
            }
            None => {
                if self.panning.get_untracked() {
                    viewport.update(|it| {
                        *it = it.panned(Spot {
                            x: now.x - before.x,
                            y: now.y - before.y,
                        })
                    });
                }
            }
        }
    }

    fn lifted(self, event: ev::PointerEvent) {
        self.touching
            .update_value(|fingers| _ = fingers.remove(&event.pointer_id()));
    }

    /// The board itself pressed: nothing stays selected, and the board is panned.
    fn pressed(self, event: ev::PointerEvent) {
        self.handles.selected.set(None);
        self.panning.set(true);
        grabbed(&event);
    }

    fn still_panning(self) {
        if self.touching.with_value(HashMap::is_empty) {
            self.panning.set(false);
        }
    }

    fn wheeled(self, event: ev::WheelEvent) {
        let Some((towards, by)) = zoom_asked(&event) else {
            return;
        };

        self.handles
            .viewport
            .update(|it| *it = it.zoomed(towards, by));
    }

    /// A new idea asked for where the board itself is double-clicked, where the author may write.
    fn double_clicked(self, event: ev::MouseEvent) {
        if event.target() != event.current_target() || !self.handles.may_write.get_untracked() {
            return;
        }

        let Some(pointed) = pointed_at(&event) else {
            return;
        };
        let at = self.handles.viewport.get_untracked().on_board(pointed);

        self.handles.naming.set(Some(Naming::Capturing {
            at: around(at, CARD),
        }));
    }

    fn view(self) -> impl IntoView {
        let viewport = self.handles.viewport;

        html::section()
            .class("corkboard")
            .node_ref(self.surface)
            .attr("aria-label", speech::said("board"))
            .attr("style", move || viewport.get().grid(DOTS))
            .on(ev::capture(ev::pointerdown), move |event| {
                self.touched(event)
            })
            .on(ev::capture(ev::pointermove), move |event| self.moved(event))
            .on(ev::capture(ev::pointerup), move |event| self.lifted(event))
            .on(ev::capture(ev::pointercancel), move |event| {
                self.lifted(event)
            })
            .on(ev::pointerdown, move |event| self.pressed(event))
            .on(ev::pointerup, move |_| self.still_panning())
            .on(ev::pointercancel, move |_| self.still_panning())
            .on(ev::wheel, move |event| self.wheeled(event))
            .on(ev::dblclick, move |event| self.double_clicked(event))
            .on(ev::keydown, move |event| {
                if event.key() == "Escape" {
                    self.handles.selected.set(None);
                }
            })
            .child((
                self.pinned(),
                move || {
                    let (idea, at) = self.chosen()?;

                    Some(chrome::actions(self.page_of(&idea), idea, at, self.handles))
                },
                chrome::zooming(viewport, self.surface),
            ))
    }

    /// The ideas pinned, and the field naming one, on the surface the viewport moves.
    fn pinned(self) -> impl IntoView {
        let handles = self.handles;

        html::div()
            .class("surface")
            .attr("style", move || handles.viewport.get().surface())
            .child((
                move || {
                    handles
                        .board
                        .pinned()
                        .into_iter()
                        .map(|(idea, at)| {
                            PinnedCard::of(self.page_of(&idea), idea, at, handles).view()
                        })
                        .collect::<Vec<_>>()
                },
                move || {
                    handles
                        .naming
                        .get()
                        .map(|open| chrome::naming(open, handles))
                },
            ))
    }
}

fn pointed_at(event: &ev::MouseEvent) -> Option<Spot> {
    let within = event
        .current_target()
        .and_then(|it| it.dyn_into::<HtmlElement>().ok())?;
    let edge = within.get_bounding_client_rect();

    Some(Spot {
        x: event.client_x() as i64 - edge.left() as i64,
        y: event.client_y() as i64 - edge.top() as i64,
    })
}

fn around(middle: Spot, size: Size) -> Placement {
    Placement {
        spot: carrying::snapped(Spot {
            x: middle.x - size.width / 2,
            y: middle.y - size.height / 2,
        }),
        size,
    }
}

fn grabbed(event: &ev::PointerEvent) {
    if let Some(board) = event
        .current_target()
        .and_then(|it| it.dyn_into::<HtmlElement>().ok())
    {
        let _ = board.set_pointer_capture(event.pointer_id());
    }
}

fn zoom_asked(event: &ev::WheelEvent) -> Option<(Spot, f64)> {
    if !event.ctrl_key() && !event.meta_key() {
        return None;
    }
    event.prevent_default();

    let within = event
        .current_target()
        .and_then(|it| it.dyn_into::<HtmlElement>().ok())?;
    let edge = within.get_bounding_client_rect();

    Some((
        Spot {
            x: event.client_x() as i64 - edge.left() as i64,
            y: event.client_y() as i64 - edge.top() as i64,
        },
        match event.delta_y() < 0.0 {
            true => NEARER,
            false => 1.0 / NEARER,
        },
    ))
}

fn pinnable(idea: Idea, handles: Handles) -> impl IntoView {
    let shown = idea.shown_as().to_owned();
    let idea = StoredValue::new(idea.id);
    let named = StoredValue::new(shown.clone());

    html::li().child(
        html::button()
            .r#type("button")
            .attr("aria-label", move || {
                named.with_value(|named| {
                    speech::say_with("board-pin", &[("idea", named.as_str().into())])
                })
            })
            .attr("disabled", move || {
                (!handles.may_write.get()).then_some("disabled")
            })
            .on(ev::click, move |_| {
                handles
                    .board
                    .pin(idea.get_value(), handles.viewport.get_untracked());
            })
            .child(shown),
    )
}
