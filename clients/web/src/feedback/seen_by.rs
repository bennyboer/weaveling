use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::model::Visibility;
use crate::feedback::piece_shown::SeenBy;
use crate::speech;

/// Who will see a comment being begun, chosen by whoever may write for the readers: the members, as they see every comment,
/// or the readers too, which it says once chosen.
pub(crate) fn chosen(visibility: RwSignal<Visibility>) -> impl IntoView {
    let choice = move |shown: Visibility, said: &'static str| {
        crate::shared::components::button_group::group_button(
            Signal::derive(move || visibility.get() == shown),
            move || visibility.set(shown),
            speech::said(said),
            None,
        )
    };

    html::div().class("seen-by").child((
        html::span()
            .class("label")
            .child(speech::said("feedback-seen-by")),
        crate::shared::components::button_group::button_group(
            speech::said("feedback-seen-by"),
            (
                choice(Visibility::Members, "feedback-seen-by-members"),
                choice(Visibility::Readers, "feedback-seen-by-readers"),
            ),
        ),
        move || {
            (visibility.get() == Visibility::Readers).then(|| {
                html::p()
                    .class("hint")
                    .child(speech::said("feedback-seen-by-readers-hint"))
            })
        },
    ))
}

/// The picker narrowing comments to those seen by someone: anyone, the readers, and the members,
/// or, for a guest, their own, seen by them and the authors.
pub(crate) fn picker(chosen: RwSignal<Option<SeenBy>>, as_a_guest: bool) -> impl IntoView {
    let option = move |value: Option<SeenBy>, said: &'static str| {
        html::option()
            .value(value.map(SeenBy::called).unwrap_or_default())
            .selected(move || chosen.get() == value)
            .child(speech::said(said))
    };
    let theirs = match as_a_guest {
        true => SeenBy::YouAndTheAuthors,
        false => SeenBy::TheMembers,
    };

    html::label().class("seen-by-picker").child((
        html::span().child(speech::said("feedback-seen-by")),
        html::select()
            .on(ev::change, move |event| {
                chosen.set(SeenBy::read(&event_target_value(&event)))
            })
            .child((
                option(None, "feedback-seen-by-anyone"),
                option(Some(SeenBy::TheReaders), SeenBy::TheReaders.said()),
                option(Some(theirs), theirs.said()),
            )),
    ))
}
