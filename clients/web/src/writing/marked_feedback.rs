use std::time::Duration;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::model::{About, Feedback, FeedbackId, ReadingCopyPlace};
use crate::feedback::pending::PendingHere;
use crate::feedback::under_the_mark::{MarkedPiece, Marks};
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::inspector::Inspected;

/// How long the pointer rests on a mark in the text being written before its card shows,
/// longer than while reading, so working beside a mark never brings it up.
const CARD_AFTER: Duration = Duration::from_millis(800);

/// The comments not done yet under a mark in the text being written, in a card once the pointer rests on it:
/// the copy each was given in, a way to mark it done, and its scene's feedback in the inspector.
/// A tap on a mark, as on touch, opens its scene's feedback in the inspector at once.
#[derive(Clone, Copy)]
pub struct MarkedFeedback {
    desk: WritingDesk,
    pending: PendingHere,
    /// The project's reading copies, for the name of the one each comment was given in.
    copies: LocalResource<Vec<ListedReadingCopy>>,
}

impl MarkedFeedback {
    pub fn in_project(project: ProjectId, pending: PendingHere, desk: WritingDesk) -> Self {
        let project = StoredValue::new(project);

        Self {
            desk,
            pending,
            copies: LocalResource::new(move || {
                let project = project.get_value();

                async move {
                    crate::readings::service::copies(&project)
                        .await
                        .unwrap_or_default()
                }
            }),
        }
    }

    fn named(self, copy: &ReadingCopyId) -> Option<String> {
        self.copies.get().and_then(|listed| {
            listed
                .iter()
                .find(|listed| &listed.id == copy)
                .map(|listed| listed.name.clone())
        })
    }

    /// Opens the feedback of the scene a piece was given on in the inspector.
    fn inspect(self, piece: &Feedback) {
        let About::ReadingCopy { place, .. } = &piece.about;
        if let ReadingCopyPlace::Passage { scene, .. } = place {
            self.desk.inspector.follow(Inspected::Scene(scene.clone()));
            self.desk.inspector.drawer().open();
        }
    }

    pub fn view(self) -> impl IntoView {
        let pending = self.pending;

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
            actions: move |piece: Feedback| self.actions(piece).into_any(),
            tapped: move |piece: Feedback| self.inspect(&piece),
        })
    }

    /// The copy a piece was given in, its done mark, and what opens it in the inspector.
    fn actions(self, piece: Feedback) -> impl IntoView {
        let About::ReadingCopy { reading_copy, .. } = piece.about.clone();

        (
            html::span().class("in-copy").child(move || {
                self.named(&reading_copy).map(|name| {
                    let mut told = FluentArgs::new();
                    told.set("copy", name);
                    speech::say_with_args("mark-card-in-copy", &told)
                })
            }),
            html::div().class("buttons").child((
                self.done_mark(piece.id.clone(), piece.done),
                html::button()
                    .r#type("button")
                    .class("open-in-inspector")
                    .on(ev::click, move |_| self.inspect(&piece))
                    .child(speech::said("mark-card-inspector")),
            )),
        )
    }

    /// Marks a piece done, or not done, at once; it shows as it was if marking failed.
    fn done_mark(self, piece: FeedbackId, done: bool) -> impl IntoView {
        let id = StoredValue::new(piece);
        let pending = self.pending;
        let shown_done = RwSignal::new(done);
        let marking_done = Action::new_local(move |done: &bool| {
            let (id, done) = (id.get_value(), *done);
            shown_done.set(done);

            async move {
                match crate::feedback::service::mark_done(&id, done).await {
                    Ok(_) => pending.again(),
                    Err(_) => _ = shown_done.try_set(!done),
                }
            }
        });

        crate::feedback::column::done_mark(done, shown_done, marking_done, Signal::stored(true))
    }
}
