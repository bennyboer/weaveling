use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::model::Visibility;
use crate::comments::piece_shown::SeenBy;
use crate::speech;

/// Who will see a comment being begun, chosen by a member: the members, the readers too where they may write for them,
/// or only themselves, each said once chosen where it is not the members.
pub(crate) fn chosen(
    visibility: RwSignal<Visibility>,
    for_the_readers: Signal<bool>,
) -> impl IntoView {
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
            .child(speech::said("comments-seen-by")),
        crate::shared::components::button_group::button_group(
            speech::said("comments-seen-by"),
            (
                choice(Visibility::Members, "comments-seen-by-members"),
                move || {
                    for_the_readers
                        .get()
                        .then(|| choice(Visibility::Readers, "comments-seen-by-readers"))
                },
                choice(Visibility::Private, "comments-seen-by-only-me"),
            ),
        ),
        move || {
            let hint = match visibility.get() {
                Visibility::Members => None,
                Visibility::Readers => Some("comments-seen-by-readers-hint"),
                Visibility::Private => Some("comments-seen-by-only-me-hint"),
            };

            hint.map(|hint| html::p().class("hint").child(speech::said(hint)))
        },
    ))
}

/// The picker narrowing comments to those seen by someone: anyone, the readers, the members and only oneself,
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
        html::span().child(speech::said("comments-seen-by")),
        html::select()
            .on(ev::change, move |event| {
                chosen.set(SeenBy::read(&event_target_value(&event)))
            })
            .child((
                option(None, "comments-seen-by-anyone"),
                option(Some(SeenBy::TheReaders), SeenBy::TheReaders.said()),
                option(Some(theirs), theirs.said()),
                (!as_a_guest).then(|| option(Some(SeenBy::OnlyMe), SeenBy::OnlyMe.said())),
            )),
    ))
}
