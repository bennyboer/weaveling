use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::components::disclosure::Disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// The ⋮ beside a row in the links dialog, shown on a narrow screen in place of the row's buttons.
/// It opens a list with what may be done with the row, which a choice closes,
/// giving the focus back to the ⋮.
pub(crate) fn row_menu<V: IntoView + 'static>(
    labelled: String,
    disclosure: Disclosure,
    items: impl Fn() -> V + Send + Sync + 'static,
) -> impl IntoView {
    disclosure.holder().class("narrow").child((
        disclosure
            .button()
            .class("menu-button")
            .attr("aria-label", labelled.clone())
            .attr("title", labelled)
            .child(icons::mark(Icon::More)),
        disclosure.shown(move || {
            html::div()
                .class("menu")
                .on(ev::click, move |_| disclosure.give_focus_back())
                .child(items())
        }),
    ))
}

/// One item in a row's menu. One that cannot be undone easily is red.
pub(crate) fn row_menu_item(
    label: &'static str,
    danger: bool,
    chosen: impl Fn() + 'static,
) -> impl IntoView {
    html::button()
        .r#type("button")
        .class(("danger", danger))
        .on(ev::click, move |_| chosen())
        .child(speech::said(label))
}
