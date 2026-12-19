use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::column as feedback;
use crate::feedback::column::Commenting;
use crate::readings::contents::CONTENTS;
use crate::shared::components::drawer::Drawer;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// On a phone the contents, and a copy's feedback, open from the status bar, as no tab may lie over the text.
/// Where the drawers' edges hold no tab, as on a phone, the contents and a copy's feedback open from a bar above the text,
/// each named, and the feedback with how much of it is not done yet.
pub(crate) fn toggles(rail: Drawer, said: Option<(Drawer, Commenting)>) -> impl IntoView {
    html::div().class("drawer-toggles").child((
        DrawerToggle {
            drawer: rail,
            named: "contents",
            controls: CONTENTS,
            icon: Icon::Section,
            counted: Signal::stored(0),
        }
        .view(),
        said.map(|(said, commenting)| {
            DrawerToggle {
                drawer: said,
                named: "feedback",
                controls: feedback::FEEDBACK,
                icon: Icon::Comment,
                counted: Signal::derive(move || commenting.not_done()),
            }
            .view()
        }),
    ))
}

/// A button above the text that opens a drawer or closes it: named, with its icon,
/// and with how much in the drawer is counted, where anything is.
struct DrawerToggle {
    drawer: Drawer,
    named: &'static str,
    /// The id of the drawer it opens.
    controls: &'static str,
    icon: Icon,
    counted: Signal<usize>,
}

impl DrawerToggle {
    fn view(self) -> impl IntoView {
        let (drawer, counted) = (self.drawer, self.counted);

        html::button()
            .r#type("button")
            .attr("aria-label", speech::said(self.named))
            .attr("aria-controls", self.controls)
            .attr("aria-expanded", move || drawer.is_open().to_string())
            .on(ev::click, move |_| drawer.toggle())
            .child((
                icons::mark(self.icon),
                html::span().child(speech::said(self.named)),
                move || {
                    let count = counted.get();

                    (count > 0).then(|| {
                        html::span()
                            .class("count")
                            .attr("aria-hidden", "true")
                            .child(count.to_string())
                    })
                },
            ))
    }
}
