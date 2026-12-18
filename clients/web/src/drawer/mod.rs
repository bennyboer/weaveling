mod apart;
mod handle;
pub mod width;

pub use apart::keep_apart;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::drawer::handle::Grows;
use crate::drawer::width::DrawerWidth;
use crate::icons;
use crate::icons::Icon;
use crate::kept;
use crate::speech;

const OPEN: &str = "open";
const SHUT: &str = "shut";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub struct Drawer {
    kept: StoredValue<String>,
    open: RwSignal<bool>,
    width: DrawerWidth,
}

impl Drawer {
    pub fn as_last_left(kept: &str, open_at_first: bool) -> Self {
        let open = kept::recall(kept).map_or(open_at_first, |kept| kept == OPEN);

        Self {
            kept: StoredValue::new(kept.to_owned()),
            open: RwSignal::new(open),
            width: DrawerWidth::as_last_left(format!("{kept}.width")),
        }
    }

    pub fn width(self) -> DrawerWidth {
        self.width
    }

    pub fn is_open(self) -> bool {
        self.open.get()
    }

    pub fn toggle(self) {
        self.keep_open(!self.open.get_untracked());
    }

    pub fn open(self) {
        self.keep_open(true);
    }

    pub fn close(self) {
        self.keep_open(false);
    }

    fn keep_open(self, open: bool) {
        self.open.set(open);

        self.kept
            .with_value(|kept| kept::keep(kept, if open { OPEN } else { SHUT }));
    }
}

pub struct Inside<Head, Body> {
    pub id: &'static str,
    pub named: TextProp,
    pub called: &'static str,
    pub head: Head,
    pub body: Body,
}

pub fn drawer<Head, Body>(
    drawer: Drawer,
    edge: Edge,
    tab: impl Fn() -> String + Send + Sync + 'static,
    inside: Inside<Head, Body>,
) -> impl IntoView
where
    Head: IntoView + 'static,
    Body: IntoView + 'static,
{
    let Inside {
        id,
        named,
        called,
        head,
        body,
    } = inside;
    let width = drawer.width();
    let along = match edge {
        Edge::Left => "left",
        Edge::Right => "right",
    };
    let edge_class = match edge {
        Edge::Left => "from-left",
        Edge::Right => "from-right",
    };
    let escaping = move |event: ev::KeyboardEvent| {
        if event.key() == "Escape" && drawer.open.get_untracked() {
            event.stop_propagation();
            drawer.close();
        }
    };
    let held: NodeRef<html::Aside> = NodeRef::new();
    let shown_above = crate::drawer::shown_above(held, drawer);

    (
        html::button()
            .r#type("button")
            .class(format!("drawer-tab {edge_class}"))
            .attr("aria-expanded", move || drawer.is_open().to_string())
            .attr("aria-controls", id)
            .style((along, move || match drawer.is_open() {
                true => format!("{}px", width.shown()),
                false => "0px".to_owned(),
            }))
            .on(ev::click, move |_| drawer.toggle())
            .on(ev::keydown, escaping)
            .child((html::span().child(tab), move || {
                match (edge, drawer.is_open()) {
                    (Edge::Right, false) | (Edge::Left, true) => icons::mark(Icon::PullOut),
                    (Edge::Right, true) | (Edge::Left, false) => icons::mark(Icon::PushIn),
                }
            })),
        html::aside()
            .node_ref(held)
            .id(id)
            .class(format!("drawer {edge_class} {id}"))
            .attr("aria-label", move || named.get())
            .attr("hidden", move || (!drawer.is_open()).then_some(""))
            .style(("width", move || format!("{}px", width.shown())))
            .style(("--shown-above", move || format!("{}px", shown_above.get())))
            .on(ev::keydown, escaping)
            .child((
                crate::drawer::handle::drawer_handle(
                    width,
                    match edge {
                        Edge::Left => Grows::Rightwards,
                        Edge::Right => Grows::Leftwards,
                    },
                    move || speech::say_about("drawer-resize", "drawer", called),
                ),
                html::div().class("inside").child((
                    html::div().class("head").child((
                        head,
                        html::button()
                            .r#type("button")
                            .class("shut")
                            .attr("aria-label", move || {
                                speech::say_about("drawer-close", "drawer", called)
                            })
                            .on(ev::click, move |_| drawer.close())
                            .child("\u{00d7}"),
                    )),
                    body,
                )),
            )),
    )
}

/// How far down the window a drawer begins while the page above it is in sight, followed as the page scrolls
/// and the window changes, so what the drawer holds never runs past the window's foot, out of reach.
fn shown_above(held: NodeRef<html::Aside>, drawer: Drawer) -> RwSignal<f64> {
    let above = RwSignal::new(0.0);
    let measured = move || {
        let top = held
            .get_untracked()
            .map_or(0.0, |aside| aside.get_bounding_client_rect().top().max(0.0));
        if above.get_untracked() != top {
            _ = above.try_set(top);
        }
    };
    let scrolling = window_event_listener(ev::scroll, move |_| measured());
    let resizing = window_event_listener(ev::resize, move |_| measured());
    on_cleanup(move || {
        scrolling.remove();
        resizing.remove();
    });
    Effect::new(move |_| {
        if drawer.is_open() {
            _ = request_animation_frame(measured);
        }
    });

    above
}
