use std::time::Duration;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::model::{Comment, CommentId, ReadingCopyPlace};
use crate::comments::pending::PendingHere;
use crate::comments::under_the_mark::{MarkedPiece, Marks};
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::inspector::Inspected;

/// How long the pointer rests on a mark in the text being written before its card shows,
/// longer than while reading, so working beside a mark never brings it up.
const CARD_AFTER: Duration = Duration::from_millis(800);

/// The comments not done yet under a mark in the text being written, in a card once the pointer rests on it:
/// the copy each was given in, a way to mark it done, and its scene's comments in the inspector.
/// A tap on a mark, as on touch, opens its scene's comments in the inspector at once.
#[derive(Clone, Copy)]
pub struct MarkedComments {
    desk: WritingDesk,
    pending: PendingHere,
    /// The project's reading copies, for the name of the one each comment was given in.
    copies: LocalResource<Vec<ListedReadingCopy>>,
}

impl MarkedComments {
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

    /// Opens the comments of the scene a piece was given on in the inspector.
    fn inspect(self, piece: &Comment) {
        if let Some((_, ReadingCopyPlace::Passage { scene, .. })) = piece.about.in_reading_copy() {
            self.desk.inspector.follow(Inspected::Scene(scene.clone()));
            self.desk.inspector.drawer().open();
        }
    }

    pub fn view(self) -> impl IntoView {
        let pending = self.pending;

        crate::comments::under_the_mark::card_on_the_marks(Marks {
            text: ".writing",
            marked: move || {
                pending
                    .pieces_on_passages()
                    .into_iter()
                    .filter_map(|(piece, passage)| {
                        crate::comments::marks::found(&passage)
                            .map(|words| MarkedPiece { piece, words })
                    })
                    .collect()
            },
            resting: CARD_AFTER,
            actions: move |piece: Comment| self.actions(piece).into_any(),
            tapped: move |piece: Comment| self.inspect(&piece),
        })
    }

    /// The copy a piece was given in, its done mark, and what opens it in the inspector.
    fn actions(self, piece: Comment) -> impl IntoView {
        let reading_copy = piece
            .about
            .in_reading_copy()
            .map(|(reading_copy, _)| reading_copy.clone());

        (
            html::span().class("in-copy").child(move || {
                reading_copy
                    .as_ref()
                    .and_then(|reading_copy| self.named(reading_copy))
                    .map(|name| speech::say_with("mark-card-in-copy", &[("copy", name.into())]))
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
    fn done_mark(self, piece: CommentId, done: bool) -> impl IntoView {
        let id = StoredValue::new(piece);
        let pending = self.pending;
        let shown_done = RwSignal::new(done);
        let marking_done = Action::new_local(move |done: &bool| {
            let (id, done) = (id.get_value(), *done);
            shown_done.set(done);

            async move {
                match crate::comments::service::mark_done(&id, done).await {
                    Ok(_) => pending.again(),
                    Err(_) => _ = shown_done.try_set(!done),
                }
            }
        });

        crate::comments::column::done_mark(done, shown_done, marking_done, Signal::stored(true))
    }
}
