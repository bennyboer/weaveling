use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, FocusEvent, KeyboardEvent};

use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::opening::OpeningLine;

/// The "+" on the line a new scene begins on, offering an image to begin it with.
/// It is left out of the Tab order; Alt+F10 reaches it, and Escape goes back to the line.
#[derive(Clone, Copy)]
pub(super) struct Offer {
    line: OpeningLine,
    open: RwSignal<bool>,
    toward_the_start: RwSignal<bool>,
}

impl Offer {
    pub(super) fn on(line: OpeningLine) -> Self {
        Self {
            line,
            open: RwSignal::new(false),
            toward_the_start: RwSignal::new(false),
        }
    }

    /// Escape closes the menu, or goes back to the line once it is closed.
    fn escape(self, event: &KeyboardEvent) {
        if event.key() != "Escape" {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
        if self.open.get_untracked() {
            self.open.set(false);
        } else {
            self.line.back_to_the_line();
        }
    }

    /// The focus left the offer: the line is no longer attended unless the focus stayed on it.
    fn left(self, event: &FocusEvent) {
        let left = event
            .related_target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .is_none_or(|target| target.closest(".opening-line").ok().flatten().is_none());
        if left {
            self.line.attended.set(false);
        }
    }

    pub(super) fn view(self, placed: String) -> impl IntoView {
        let open = self.open;

        html::div()
            .class("adding")
            .style(placed)
            .on(ev::keydown, move |event| self.escape(&event))
            .on(ev::focusout, move |event| self.left(&event))
            .child((
                html::button()
                    .r#type("button")
                    .class("add")
                    .attr("aria-label", move || speech::say("adding-insert"))
                    .attr("title", move || speech::say("adding-insert"))
                    .attr("aria-haspopup", "menu")
                    .attr("tabindex", "-1")
                    .attr("aria-expanded", move || open.get().to_string())
                    .on(ev::pointerdown, |event| event.prevent_default())
                    .on(ev::click, move |event| {
                        self.toward_the_start.set(
                            crate::writing::formatting_toolbar::in_the_right_half(&event),
                        );
                        open.update(|open| *open = !*open);
                    })
                    .child(icons::mark(Icon::Plus)),
                move || open.get().then(|| self.menu()),
            ))
    }

    fn menu(self) -> impl IntoView {
        let toward_the_start = self.toward_the_start.get_untracked();

        html::div()
            .class(crate::writing::formatting_toolbar::menu_class(
                toward_the_start,
            ))
            .role("menu")
            .child(
                html::button()
                    .r#type("button")
                    .role("menuitem")
                    .on(ev::pointerdown, |event| event.prevent_default())
                    .on(ev::click, move |_| {
                        self.open.set(false);
                        self.line.ask_for_an_image();
                    })
                    .child(speech::said("adding-image")),
            )
    }
}
