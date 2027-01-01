use std::collections::HashMap;

use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::comments::model::{About, Comment, ReadingCopyPlace};
use crate::comments::piece_shown;
use crate::projects::model::ProjectId;
use crate::readings::model::WorkOutline;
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
/// comments are on; the text of the work is not needed for that.
pub(crate) fn read_into(project: &ProjectId, work: RwSignal<Option<WorkOutline>>) {
    let project = project.clone();
    leptos::task::spawn_local(async move {
        if let Ok(sections) = readings::live_outline(&project).await {
            _ = work.try_set(Some(WorkOutline { sections }));
        }
    });
}

/// What a piece is about, told as every kind of subject tells it, so the view itself knows none of them:
/// the line naming the kind, the thing and where in it; what in it was said on, as a quote of the text; and where it opens.
pub(crate) fn told_of(
    piece: &Comment,
    project: &str,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    work: RwSignal<Option<WorkOutline>>,
) -> (AnyView, AnyView, AnyView) {
    match &piece.about {
        About::ReadingCopy {
            reading_copy,
            place,
        } => (
            about_line(reading_copy.clone(), place.clone(), copies, work).into_any(),
            said_on(place),
            html::a()
                .class("open-in-copy")
                .href(route::comment_in_reading_copy(
                    project,
                    reading_copy,
                    &piece.id,
                ))
                .child(speech::said("comments-open-in-copy"))
                .into_any(),
        ),
        About::LiveWork { .. } => (
            // TODO C7f: the Comments view names the live scene or section, and opens it in the writing view.
            ().into_any(),
            piece
                .about
                .quote()
                .map(|quote| html::p().class("quote").child(quote.to_owned()))
                .into_any(),
            ().into_any(),
        ),
    }
}

/// The line naming what a piece in a copy is on: the kind, the place in the work as it reads now, and the copy.
fn about_line(
    reading_copy: ReadingCopyId,
    place: ReadingCopyPlace,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    work: RwSignal<Option<WorkOutline>>,
) -> impl IntoView {
    html::div().class("about-line").child((
        html::span()
            .class("kind")
            .attr("role", "img")
            .attr("aria-label", speech::said("comments-kind-text"))
            .attr("title", speech::said("comments-kind-text"))
            .child(icons::mark(Icon::Scene)),
        html::b().child(move || crate::comments::view::told::named_in_the_work(&place, work)),
        html::span().class("in").child(move || {
            copies.get().and_then(|copies| {
                copies.get(&reading_copy).map(|listed| {
                    speech::say_with("comments-in-copy", &[("copy", listed.name.as_str().into())])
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
                speech::say_with("comments-quote", &[("quote", quote.as_str().into())]),
            )
            .child(speech::say_with(
                "comments-quote",
                &[("quote", piece_shown::shortened(quote).into())],
            ))
            .into_any(),
        ReadingCopyPlace::Scene(_) => html::p()
            .class("on")
            .child(speech::said("comments-on-the-scene"))
            .into_any(),
        ReadingCopyPlace::Section(_) => html::p()
            .class("on")
            .child(speech::said("comments-on-the-section"))
            .into_any(),
        ReadingCopyPlace::Whole => ().into_any(),
    }
}

/// The name of a place in the work, as it reads now: a section's title, the section a scene lies in, or the whole work.
fn named_in_the_work(place: &ReadingCopyPlace, work: RwSignal<Option<WorkOutline>>) -> String {
    let titled = |found: Option<String>| match found.filter(|title| !title.trim().is_empty()) {
        Some(title) => title,
        None => speech::say("heading-untitled"),
    };

    match place {
        ReadingCopyPlace::Whole => speech::say("comments-whole-work"),
        ReadingCopyPlace::Section(section) => titled(work.with(|held| {
            held.iter()
                .flat_map(|held| &held.sections)
                .find(|outlined| &outlined.section == section)
                .map(|outlined| outlined.title.clone())
        })),
        ReadingCopyPlace::Scene(scene) | ReadingCopyPlace::Passage { scene, .. } => {
            titled(work.with(|held| {
                held.iter()
                    .flat_map(|held| &held.sections)
                    .find(|outlined| outlined.scenes.contains(scene))
                    .map(|outlined| outlined.title.clone())
            }))
        }
    }
}
