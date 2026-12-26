use leptos::prelude::*;
use leptos::tachys::html::attribute::Attribute;
use leptos::tachys::html::element::HtmlElement;
use leptos::{ev, html};
use send_wrapper::SendWrapper;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::Element;

use crate::shared::components::open_menu::OpenMenu;

/// A button that shows something beside it, a menu, a list or a small panel, and the holder around both.
/// A click outside the holder closes it, wherever the click lands, even in another popup.
/// So only one is ever open. Escape closes it too; pressed inside the holder,
/// it gives the focus back to the button.
#[derive(Clone, Copy)]
pub struct Disclosure {
    open: Signal<bool>,
    toggling: Callback<()>,
    closing: Callback<()>,
    holder: NodeRef<html::Div>,
    button: NodeRef<html::Button>,
}

impl Disclosure {
    /// One that keeps by itself whether it is open.
    pub fn new() -> Self {
        let open = RwSignal::new(false);

        Self::over(
            open.into(),
            move || open.update(|open| *open = !*open),
            move || open.set(false),
        )
    }

    /// One row's of a list, whose `menu` keeps which row's is open.
    pub fn of_row<K: Clone + PartialEq + Send + Sync + 'static>(menu: OpenMenu<K>, row: K) -> Self {
        let row = StoredValue::new(row);

        Self::over(
            Signal::derive(move || row.with_value(|row| menu.is_open(row))),
            move || row.with_value(|row| menu.toggle(row)),
            move || menu.close(),
        )
    }

    /// One whose openness is kept elsewhere: `open` tells it, `toggle` and `close` change it.
    pub fn over(
        open: Signal<bool>,
        toggle: impl Fn() + Send + Sync + 'static,
        close: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let disclosure = Self {
            open,
            toggling: Callback::new(move |()| toggle()),
            closing: Callback::new(move |()| close()),
            holder: NodeRef::new(),
            button: NodeRef::new(),
        };
        let holder = disclosure.holder;
        crate::shared::components::disclosure::closed_by_a_click_outside(
            move || {
                holder
                    .try_get_untracked()
                    .flatten()
                    .map(Element::from)
                    .into_iter()
                    .collect()
            },
            move || disclosure.close(),
        );
        let escaping = window_event_listener(ev::keydown, move |event| {
            if event.key() == "Escape" {
                disclosure.close();
            }
        });
        on_cleanup(move || escaping.remove());

        disclosure
    }

    pub fn close(self) {
        if self.open.try_get_untracked().unwrap_or(false) {
            self.closing.run(());
        }
    }

    pub fn toggle(self) {
        self.toggling.run(());
    }

    /// Gives the focus back to the button, as a choice in what it shows closes it.
    pub fn give_focus_back(self) {
        crate::shared::components::disclosure::focus_given_back(self.button);
    }

    /// The holder around the button and what it shows.
    pub fn holder(self) -> HtmlElement<html::Div, impl Attribute, ()> {
        html::div().node_ref(self.holder).on(
            ev::keydown,
            crate::shared::components::disclosure::closed_on_escape(
                move || self.open.get_untracked(),
                move || self.close(),
                self.button,
            ),
        )
    }

    /// The button that opens and closes it.
    pub fn button(self) -> HtmlElement<html::Button, impl Attribute, ()> {
        html::button()
            .node_ref(self.button)
            .r#type("button")
            .attr("aria-expanded", move || self.open.get().to_string())
            .on(ev::click, move |_| self.toggle())
    }

    /// What it shows, while it is open.
    pub fn shown<V: IntoView>(
        self,
        what: impl Fn() -> V + Send + Sync + 'static,
    ) -> impl Fn() -> Option<V> + Send + Sync + 'static {
        move || self.open.get().then(&what)
    }
}

impl Default for Disclosure {
    fn default() -> Self {
        Self::new()
    }
}

/// Closes something on any click outside the elements `inside` gives.
/// The click is heard as it comes down from the window, so nothing it lands on can keep it to itself.
/// Its path is the one it took when it happened, so a click on a part that the click itself takes away
/// still counts as inside.
pub fn closed_by_a_click_outside(
    inside: impl Fn() -> Vec<Element> + 'static,
    close: impl Fn() + 'static,
) {
    let heard = Closure::<dyn Fn(web_sys::MouseEvent)>::new(move |event: web_sys::MouseEvent| {
        let path = event.composed_path();
        let shown = inside();
        if !shown.is_empty() && !shown.iter().any(|part| path.includes(part, 0)) {
            close();
        }
    })
    .into_js_value();
    _ = window().add_event_listener_with_callback_and_bool("click", heard.unchecked_ref(), true);
    let heard = SendWrapper::new(heard);
    on_cleanup(move || {
        _ = window().remove_event_listener_with_callback_and_bool(
            "click",
            heard.unchecked_ref(),
            true,
        );
    });
}

/// Gives the focus back to the button that showed a list of plain buttons below it, as the list closes.
/// Where one of the list's buttons opens a dialog, the dialog then gives the focus back to this button too.
pub fn focus_given_back(button: NodeRef<html::Button>) {
    if let Some(button) = button.get_untracked() {
        _ = button.focus();
    }
}

/// What Escape does in a list of plain buttons shown below a button, or on that button:
/// while the list is `open`, it closes it with `close` alone, leaving a dialog around it open,
/// and gives the focus back to the button.
pub fn closed_on_escape(
    open: impl Fn() -> bool + 'static,
    close: impl Fn() + 'static,
    button: NodeRef<html::Button>,
) -> impl FnMut(ev::KeyboardEvent) + 'static {
    move |event| {
        if event.key() == "Escape" && open() {
            event.stop_propagation();
            close();
            crate::shared::components::disclosure::focus_given_back(button);
        }
    }
}
