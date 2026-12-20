use leptos::prelude::*;
use leptos::{ev, html};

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
