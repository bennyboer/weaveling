use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::contents::BOOK_RAIL;
use crate::writing::desk::WritingDesk;
use crate::writing::inspecting::INSPECTOR;
use crate::writing::side::Side;

/// Where the drawers' edges hold no tab, as on a phone, the contents and the inspector open from a bar above the text, each named.
pub fn drawer_toggles(desk: WritingDesk) -> impl IntoView {
    let (rail, tray) = (desk.book_rail.drawer(), desk.inspector.drawer());

    html::div().class("drawer-toggles").child((
        (desk.side == Side::Book).then(|| {
            html::button()
                .r#type("button")
                .attr("aria-label", speech::said("contents"))
                .attr("aria-controls", BOOK_RAIL)
                .attr("aria-expanded", move || rail.is_open().to_string())
                .on(ev::click, move |_| rail.toggle())
                .child((
                    icons::mark(Icon::Section),
                    html::span().child(speech::said("contents")),
                ))
        }),
        html::button()
            .r#type("button")
            .attr("aria-label", speech::said("this-scene"))
            .attr("aria-controls", INSPECTOR)
            .attr("aria-expanded", move || tray.is_open().to_string())
            .on(ev::click, move |_| tray.toggle())
            .child((
                icons::mark(Icon::Scene),
                html::span().child(speech::said("this-scene")),
            )),
    ))
}
