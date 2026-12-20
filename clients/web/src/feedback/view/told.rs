use std::collections::HashMap;

use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::feedback::model::{About, Feedback, ReadingCopyPlace};
use crate::feedback::piece_shown;
use crate::projects::model::ProjectId;
use crate::readings::model::BookOutline;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::service as readings;
use crate::shared::browser::route;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// The project's reading copies, by their ids, to tell which copy a piece was given in.
pub(crate) fn copies_listed(
    project: &ProjectId,
) -> LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>> {
    let project = project.clone();

    LocalResource::new(move || {
        let project = project.clone();

        async move {
            readings::copies(&project)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|copy| (copy.id.clone(), copy))
                .collect()
        }
    })
}

/// Reads the outline of the project's live work into what is held, to name the sections and scenes
/// feedback is on; the text of the work is not needed for that.
pub(crate) fn read_into(project: &ProjectId, book: RwSignal<Option<BookOutline>>) {
    let project = project.clone();
    leptos::task::spawn_local(async move {
        if let Ok(sections) = readings::live_outline(&project).await {
            _ = book.try_set(Some(BookOutline { sections }));
        }
    });
}

/// What a piece is about, told as every kind of subject tells it, so the view itself knows none of them:
/// the line naming the kind, the thing and where in it; what in it was said on, as a quote of the text; and where it opens.
pub(crate) fn told_of(
    piece: &Feedback,
    project: &str,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<BookOutline>>,
) -> (AnyView, AnyView, AnyView) {
    match &piece.about {
        About::ReadingCopy {
            reading_copy,
            place,
        } => (
            about_line(reading_copy.clone(), place.clone(), copies, book).into_any(),
            said_on(place),
            html::a()
                .class("open-in-copy")
                .href(format!(
                    "{}?feedback={}",
                    route::reading_copy(project, &reading_copy.to_string()),
                    piece.id
                ))
                .child(speech::said("feedback-open-in-copy"))
                .into_any(),
        ),
    }
}

/// The line naming what a piece in a copy is on: the kind, the place in the book as it reads now, and the copy.
fn about_line(
    reading_copy: ReadingCopyId,
    place: ReadingCopyPlace,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<BookOutline>>,
) -> impl IntoView {
    html::div().class("about-line").child((
        html::span()
            .class("kind")
            .attr("role", "img")
            .attr("aria-label", speech::said("feedback-kind-text"))
            .attr("title", speech::said("feedback-kind-text"))
            .child(icons::mark(Icon::Scene)),
        html::b().child(move || crate::feedback::view::told::named_in_the_book(&place, book)),
        html::span().class("in").child(move || {
            copies.get().and_then(|copies| {
                copies.get(&reading_copy).map(|listed| {
                    speech::say_with("feedback-in-copy", &[("copy", listed.name.as_str().into())])
                })
            })
        }),
    ))
}

/// What in a copy a piece was said on: a quote of its passage, the scene or the section; nothing for the whole.
fn said_on(place: &ReadingCopyPlace) -> AnyView {
    match place {
        ReadingCopyPlace::Passage { quote, .. } => html::p()
            .class("quote")
            .attr(
                "title",
                speech::say_with("feedback-quote", &[("quote", quote.as_str().into())]),
            )
            .child(speech::say_with(
                "feedback-quote",
                &[("quote", piece_shown::shortened(quote).into())],
            ))
            .into_any(),
        ReadingCopyPlace::Scene(_) => html::p()
            .class("on")
            .child(speech::said("feedback-on-the-scene"))
            .into_any(),
        ReadingCopyPlace::Section(_) => html::p()
            .class("on")
            .child(speech::said("feedback-on-the-section"))
            .into_any(),
        ReadingCopyPlace::Whole => ().into_any(),
    }
}

/// The name of a place in the book, as it reads now: a section's title, the section a scene lies in, or the whole work.
fn named_in_the_book(place: &ReadingCopyPlace, book: RwSignal<Option<BookOutline>>) -> String {
    let titled = |found: Option<String>| match found.filter(|title| !title.trim().is_empty()) {
        Some(title) => title,
        None => speech::say("heading-untitled"),
    };

    match place {
        ReadingCopyPlace::Whole => speech::say("feedback-whole-work"),
        ReadingCopyPlace::Section(section) => titled(book.with(|held| {
            held.iter()
                .flat_map(|held| &held.sections)
                .find(|outlined| &outlined.section == section)
                .map(|outlined| outlined.title.clone())
        })),
        ReadingCopyPlace::Scene(scene) | ReadingCopyPlace::Passage { scene, .. } => {
            titled(book.with(|held| {
                held.iter()
                    .flat_map(|held| &held.sections)
                    .find(|outlined| outlined.scenes.contains(scene))
                    .map(|outlined| outlined.title.clone())
            }))
        }
    }
}
