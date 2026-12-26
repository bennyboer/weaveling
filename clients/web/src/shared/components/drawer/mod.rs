mod apart;
mod handle;
pub mod width;

pub use apart::keep_apart;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::browser::kept::Switch;
use crate::shared::components::drawer::handle::Grows;
use crate::shared::components::drawer::width::DrawerWidth;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
}

impl Edge {
    /// The side of the window the drawer's tab is set off from.
    fn along(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Left => "from-left",
            Self::Right => "from-right",
        }
    }

    /// Which way the drawer grows as its handle is drawn away from the edge.
    fn grows(self) -> Grows {
        match self {
            Self::Left => Grows::Rightwards,
            Self::Right => Grows::Leftwards,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Drawer {
    open: Switch,
    width: DrawerWidth,
    /// The tab that opens and closes the drawer, which takes the focus as the drawer is shut from inside.
    tab: NodeRef<html::Button>,
}

impl Drawer {
    pub fn as_last_left(kept: &str, open_at_first: bool) -> Self {
        Self {
            open: Switch::new(kept, open_at_first),
            width: DrawerWidth::as_last_left(format!("{kept}.width")),
            tab: NodeRef::new(),
        }
    }

    pub fn width(self) -> DrawerWidth {
        self.width
    }

    #[track_caller]
    pub fn is_open(self) -> bool {
        self.open.is_on()
    }

    pub fn toggle(self) {
        self.open.toggle();
    }

    pub fn open(self) {
        self.open.set(true);
    }

    pub fn close(self) {
        self.open.set(false);
    }

    /// Closes the drawer, and gives the focus to its tab, as what held the focus inside it is hidden.
    fn shut(self) {
        self.close();
        if let Some(tab) = self.tab.get_untracked() {
            _ = tab.focus();
        }
    }

    /// Closes the drawer on Escape, while it is open, so nothing behind it hears the key.
    fn close_on_escape(self, event: &ev::KeyboardEvent) {
        if event.key() == "Escape" && self.open.is_on_untracked() {
            event.stop_propagation();
            self.shut();
        }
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
    (
        crate::shared::components::drawer::tab(drawer, edge, inside.id, tab),
        crate::shared::components::drawer::held(drawer, edge, inside),
    )
}

/// The tab on the drawer's edge that opens and closes it, set off with the drawer as wide as it is shown.
fn tab(
    drawer: Drawer,
    edge: Edge,
    id: &'static str,
    tab: impl Fn() -> String + Send + Sync + 'static,
) -> impl IntoView {
    let width = drawer.width();

    html::button()
        .node_ref(drawer.tab)
        .r#type("button")
        .class(format!("drawer-tab {}", edge.class()))
        .attr("aria-expanded", move || drawer.is_open().to_string())
        .attr("aria-controls", id)
        .style((edge.along(), move || match drawer.is_open() {
            true => format!("{}px", width.shown()),
            false => "0px".to_owned(),
        }))
        .on(ev::click, move |_| drawer.toggle())
        .on(ev::keydown, move |event| drawer.close_on_escape(&event))
        .child((html::span().child(tab), move || {
            match (edge, drawer.is_open()) {
                (Edge::Right, false) | (Edge::Left, true) => icons::mark(Icon::PullOut),
                (Edge::Right, true) | (Edge::Left, false) => icons::mark(Icon::PushIn),
            }
        }))
}

/// The drawer itself, hidden while shut: its handle to make it wider, but not on a phone, its head with what closes it, and its body.
fn held<Head, Body>(drawer: Drawer, edge: Edge, inside: Inside<Head, Body>) -> impl IntoView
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
    let held: NodeRef<html::Aside> = NodeRef::new();
    let shown_above = crate::shared::components::drawer::shown_above(held, drawer);

    html::aside()
        .node_ref(held)
        .id(id)
        .class(format!("drawer {} {id}", edge.class()))
        .attr("aria-label", move || named.get())
        .attr("hidden", move || (!drawer.is_open()).then_some(""))
        .style(("width", move || format!("{}px", width.shown())))
        .style(("--shown-above", move || format!("{}px", shown_above.get())))
        .on(ev::keydown, move |event| drawer.close_on_escape(&event))
        .child((
            move || {
                (!width.on_a_phone()).then(|| {
                    crate::shared::components::drawer::handle::drawer_handle(
                        width,
                        edge.grows(),
                        move || speech::say_with("drawer-resize", &[("drawer", called.into())]),
                    )
                })
            },
            html::div().class("inside").child((
                html::div().class("head").child((
                    head,
                    html::button()
                        .r#type("button")
                        .class("shut")
                        .attr("aria-label", move || {
                            speech::say_with("drawer-close", &[("drawer", called.into())])
                        })
                        .on(ev::click, move |_| drawer.shut())
                        .child("\u{00d7}"),
                )),
                body,
            )),
        ))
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
