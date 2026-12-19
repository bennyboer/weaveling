use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// The ⋮ beside a row in the links dialog, shown on a narrow screen in place of the row's buttons.
/// It opens a menu with what may be done with the row.
pub(crate) fn row_menu<V: IntoView + 'static>(
    labelled: String,
    open: Memo<bool>,
    toggle: impl Fn() + 'static,
    items: impl Fn() -> V + Send + Sync + 'static,
) -> impl IntoView {
    html::div().class("narrow").child((
        html::button()
            .r#type("button")
            .class("menu-button")
            .attr("aria-label", labelled.clone())
            .attr("title", labelled)
            .attr("aria-haspopup", "menu")
            .attr("aria-expanded", move || open.get().to_string())
            .on(ev::click, move |_| toggle())
            .child(icons::mark(Icon::More)),
        move || {
            open.get()
                .then(|| html::div().class("menu").role("menu").child(items()))
        },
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
        .role("menuitem")
        .class(("danger", danger))
        .on(ev::click, move |_| chosen())
        .child(speech::said(label))
}
