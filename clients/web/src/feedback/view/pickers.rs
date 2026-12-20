use std::collections::HashMap;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::model::Giver;
use crate::feedback::view::chosen::Narrowed;
use crate::readings::model::BookOutline;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::speech;

/// The picker narrowing the feedback to what is about one thing: a copy, or a section or scene of the book as it reads now.
pub(super) fn about_picker(
    narrowed: RwSignal<Narrowed>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<BookOutline>>,
) -> impl IntoView {
    html::label().class("about-picker").child((
        html::span().child(speech::said("feedback-about")),
        html::select()
            .on(ev::change, move |event| {
                narrowed.set(Narrowed::read(&event_target_value(&event)))
            })
            .child((
                about_option(
                    narrowed,
                    Narrowed::Anything,
                    speech::say("feedback-about-anything"),
                ),
                move || reading_copy_options(narrowed, copies),
                move || book.with(|book| book_options(narrowed, book.as_ref())),
            )),
    ))
}

/// One thing the feedback may be narrowed to, chosen while it is.
pub(super) fn about_option(
    narrowed: RwSignal<Narrowed>,
    value: Narrowed,
    said: String,
) -> impl IntoView {
    html::option()
        .value(value.value())
        .selected(move || narrowed.with(|narrowed| narrowed == &value))
        .child(said)
}

/// The project's copies to narrow to, by their names; none while it has none.
pub(super) fn reading_copy_options(
    narrowed: RwSignal<Narrowed>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
) -> Option<impl IntoView + use<>> {
    let listed = crate::feedback::view::pickers::by_name(copies.get().unwrap_or_default());

    (!listed.is_empty()).then(|| {
        html::optgroup()
            .label(speech::say("feedback-about-copies"))
            .child(
                listed
                    .into_iter()
                    .map(|reading_copy| {
                        about_option(
                            narrowed,
                            Narrowed::ReadingCopy(reading_copy.id),
                            reading_copy.name,
                        )
                    })
                    .collect::<Vec<_>>(),
            )
    })
}

/// The copies listed, sorted by their names.
pub(super) fn by_name(copies: HashMap<ReadingCopyId, ListedReadingCopy>) -> Vec<ListedReadingCopy> {
    let mut listed: Vec<ListedReadingCopy> = copies.into_values().collect();
    listed.sort_by(|one, other| one.name.cmp(&other.name));

    listed
}

/// The sections of the book to narrow to, each with its scenes.
pub(super) fn book_options(
    narrowed: RwSignal<Narrowed>,
    book: Option<&BookOutline>,
) -> Vec<impl IntoView + use<>> {
    book.iter()
        .flat_map(|book| &book.sections)
        .map(|outlined| {
            let title = if outlined.title.trim().is_empty() {
                speech::say("heading-untitled")
            } else {
                outlined.title.clone()
            };

            html::optgroup().label(title).child((
                about_option(
                    narrowed,
                    Narrowed::Section(outlined.section.clone()),
                    speech::say("feedback-about-section"),
                ),
                outlined
                    .scenes
                    .iter()
                    .enumerate()
                    .map(|(at, scene)| {
                        about_option(
                            narrowed,
                            Narrowed::Scene(scene.clone()),
                            speech::say_with(
                                "feedback-about-scene",
                                &[("number", (at + 1).to_string().into())],
                            ),
                        )
                    })
                    .collect::<Vec<_>>(),
            ))
        })
        .collect()
}

/// The picker narrowing the feedback to what one giver gave: everyone, you, or each other who gave any.
pub(super) fn giver_picker(
    by: RwSignal<Option<String>>,
    givers: LocalResource<Vec<Giver>>,
) -> impl IntoView {
    let option = move |value: Option<String>, said: String| {
        let chosen = value.clone();

        html::option()
            .value(value.unwrap_or_default())
            .selected(move || by.with(|by| by == &chosen))
            .child(said)
    };

    html::label().class("giver-picker").child((
        html::span().child(speech::said("feedback-by")),
        html::select()
            .on(ev::change, move |event| {
                let value = event_target_value(&event);
                by.set((!value.is_empty()).then_some(value));
            })
            .child((
                option(None, speech::say("feedback-by-everyone")),
                move || {
                    givers
                        .get()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|giver| {
                            let named = giver_named(&giver);
                            option(Some(giver.giver), named)
                        })
                        .collect::<Vec<_>>()
                },
            )),
    ))
}

/// A giver as the picker names them: you, a guest by the name they go by, marked as one, or by the name they signed up with;
/// one who has none any more deleted their account, and is a former member.
pub(super) fn giver_named(giver: &Giver) -> String {
    if giver.by_you {
        return speech::say("feedback-you");
    }

    match (&giver.name, giver.a_guest) {
        (Some(name), true) => {
            speech::say_with("feedback-giver-guest", &[("name", name.as_str().into())])
        }
        (Some(name), false) => name.clone(),
        (None, _) => speech::say("feedback-by-a-former-member"),
    }
}
