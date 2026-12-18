use std::time::Duration;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::model::{About, Feedback, ReadingCopyPlace};
use crate::feedback::pending::PendingHere;
use crate::feedback::under_the_mark::{MarkedPiece, Marks};
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;
use crate::writing::inspector::Inspected;
use crate::writing::write_view_state::WriteViewState;

/// How long the pointer rests on a mark in the text being written before its card shows,
/// longer than while reading, so working beside a mark never brings it up.
const CARD_AFTER: Duration = Duration::from_millis(800);

/// The comments not done yet under a mark in the text being written, in a card once the pointer rests on it:
/// the copy each was given in, a way to mark it done, and its scene's feedback in the inspector.
/// A tap on a mark, as on touch, opens its scene's feedback in the inspector at once.
pub fn card_on_the_marks(
    state: WriteViewState,
    pending: PendingHere,
    project: ProjectId,
) -> impl IntoView {
    let copies = LocalResource::new(move || {
        let project = project.clone();

        async move {
            crate::readings::service::copies(&project)
                .await
                .unwrap_or_default()
        }
    });
    let named = move |copy: &ReadingCopyId| {
        copies.get().and_then(|listed| {
            listed
                .iter()
                .find(|listed| &listed.id == copy)
                .map(|listed| listed.name.clone())
        })
    };
    let inspected = move |piece: &Feedback| {
        let About::ReadingCopy { place, .. } = &piece.about;
        if let ReadingCopyPlace::Passage { scene, .. } = place {
            state.inspector.follow(Inspected::Scene(scene.clone()));
            state.inspector.drawer().open();
        }
    };

    crate::feedback::under_the_mark::card_on_the_marks(Marks {
        text: ".writing",
        marked: move || {
            pending
                .pieces_on_passages()
                .into_iter()
                .filter_map(|(piece, passage)| {
                    crate::feedback::marks::found(&passage)
                        .map(|words| MarkedPiece { piece, words })
                })
                .collect()
        },
        resting: CARD_AFTER,
        actions: move |piece: Feedback| {
            let About::ReadingCopy { reading_copy, .. } = piece.about.clone();
            let id = piece.id.clone();

            (
                html::span().class("in-copy").child(move || {
                    named(&reading_copy).map(|name| {
                        let mut told = FluentArgs::new();
                        told.set("copy", name);
                        speech::say_with("mark-card-in-copy", &told)
                    })
                }),
                html::div().class("buttons").child((
                    {
                        let shown_done = RwSignal::new(piece.done);
                        let marking_done = Action::new_local(move |done: &bool| {
                            let (id, done) = (id.clone(), *done);
                            shown_done.set(done);

                            async move {
                                match crate::feedback::service::mark_done(&id, done).await {
                                    Ok(_) => pending.again(),
                                    Err(_) => _ = shown_done.try_set(!done),
                                }
                            }
                        });

                        crate::feedback::column::done_mark(
                            piece.done,
                            shown_done,
                            marking_done,
                            Signal::stored(true),
                        )
                    },
                    html::button()
                        .r#type("button")
                        .class("open-in-inspector")
                        .on(ev::click, move |_| inspected(&piece))
                        .child(speech::said("mark-card-inspector")),
                )),
            )
                .into_any()
        },
        tapped: move |piece: Feedback| inspected(&piece),
    })
}
