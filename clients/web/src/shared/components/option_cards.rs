use leptos::prelude::*;
use leptos::{IntoView, ev, html};

/// What a card to choose among others shows, and what choosing it does.
/// The group holds the cards of which only one is chosen.
/// A card out of reach is greyed out and cannot be chosen; its hint says why.
pub struct OptionCard<Choose, Named, Hint> {
    pub group: &'static str,
    pub chosen: Signal<bool>,
    pub unavailable: Signal<bool>,
    pub choose: Choose,
    pub named: Named,
    pub hint: Hint,
}

/// A card to choose among others in a group, as a radio button with its name and, under it, what it means.
pub fn option_card(
    card: OptionCard<impl Fn() + 'static, impl IntoView + 'static, impl IntoView + 'static>,
) -> impl IntoView {
    let OptionCard {
        group,
        chosen,
        unavailable,
        choose,
        named,
        hint,
    } = card;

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
