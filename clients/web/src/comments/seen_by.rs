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

/// Who sees a comment of one's own, changed in place: the choices a new draft offers,
/// held as they are once someone else replied, as the hint under them says.
pub(crate) fn changed(
    visibility: Visibility,
    for_the_readers: Signal<bool>,
    held: bool,
    changing: Action<Visibility, ()>,
) -> impl IntoView {
    let option = move |value: Visibility, said: &'static str| {
        html::option()
            .value(crate::comments::seen_by::called(value))
            .selected(visibility == value)
            .child(speech::said(said))
    };

    html::div().class("seen-by-change").child((
        html::label().class("seen-by-picker").child((
            html::span().child(speech::said("comments-seen-by")),
            html::select()
                .disabled(move || held || changing.pending().get())
                .on(ev::change, move |event| {
                    if let Some(to) = crate::comments::seen_by::read(&event_target_value(&event)) {
                        changing.dispatch(to);
                    }
                })
                .child((
                    option(Visibility::Members, "comments-seen-by-members"),
                    move || {
                        (for_the_readers.get() || visibility == Visibility::Readers)
                            .then(|| option(Visibility::Readers, "comments-seen-by-readers"))
                    },
                    option(Visibility::Private, "comments-seen-by-only-me"),
                )),
        )),
        held.then(|| {
            html::p()
                .class("hint")
                .child(speech::said("comments-seen-by-held"))
        }),
    ))
}

fn called(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Members => "members",
        Visibility::Readers => "readers",
        Visibility::Private => "private",
    }
}

fn read(called: &str) -> Option<Visibility> {
    match called {
        "members" => Some(Visibility::Members),
        "readers" => Some(Visibility::Readers),
        "private" => Some(Visibility::Private),
        _ => None,
    }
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
