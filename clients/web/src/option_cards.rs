use leptos::prelude::*;
use leptos::{IntoView, ev, html};

/// A card to choose among others in a group, as a radio button with its name and, under it, what it means.
/// A card out of reach is greyed out and cannot be chosen; its hint says why.
pub fn option_card(
    group: &'static str,
    chosen: Signal<bool>,
    unavailable: Signal<bool>,
    choose: impl Fn() + 'static,
    named: impl IntoView + 'static,
    hint: impl IntoView + 'static,
) -> impl IntoView {
    html::label()
        .class("option-card")
        .class(("chosen", move || chosen.get()))
        .class(("unavailable", move || unavailable.get()))
        .child((
            html::input()
                .r#type("radio")
                .name(group)
                .prop("checked", move || chosen.get())
                .prop("disabled", move || unavailable.get())
                .on(ev::change, move |_| choose()),
            html::span().class("words").child((
                html::span().class("named").child(named),
                html::span().class("hint").child(hint),
            )),
        ))
}

/// What a chosen card asks for, under it, hanging from it by a bar on the left.
pub fn within(asked: impl IntoView + 'static) -> impl IntoView {
    html::div().class("option-within").child(asked)
}
