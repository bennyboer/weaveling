use std::collections::HashMap;

use leptos::prelude::*;

use crate::comments::column::COMMENTS;
use crate::comments::model::{About, Comment, CommentId, ReadingCopyPlace, Visibility};
use crate::outline::model::SectionId;
use crate::readings;
use crate::readings::model::Work;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;
use crate::shared::components::drawer::Drawer;

/// What is being written in the column, if anything: a new draft of a comment about something,
/// or one of your drafts changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Writing {
    New(About),
    Changed(CommentId),
}

/// Begins comments on places in the reading view, from wherever a place is offered.
/// In a reading copy it opens the comments and starts a draft there about the place.
/// On the live work, which keeps changing, it asks first to make a copy the comment goes into.
/// Whoever may write for the readers, a project's owners and authors, chooses who sees the comment as it is begun.
#[derive(Clone, Copy)]
pub struct Commenting {
    reading_copy: StoredValue<Option<(ReadingCopyId, Drawer)>>,
    pub(super) comments: RwSignal<Vec<Comment>>,
    pub(super) writing: RwSignal<Option<Writing>>,
    on_the_live_work: RwSignal<Option<ReadingCopyPlace>>,
    pub(super) writing_for_the_readers: Signal<bool>,
}

impl Commenting {
    pub fn in_reading_copy(
        reading_copy: ReadingCopyId,
        drawer: Drawer,
        writing_for_the_readers: Signal<bool>,
    ) -> Self {
        Self {
            reading_copy: StoredValue::new(Some((reading_copy, drawer))),
            ..Self::on_the_live_work(writing_for_the_readers)
        }
    }

    pub fn on_the_live_work(writing_for_the_readers: Signal<bool>) -> Self {
        Self {
            reading_copy: StoredValue::new(None),
            comments: RwSignal::new(Vec::new()),
            writing: RwSignal::new(None),
            on_the_live_work: RwSignal::new(None),
            writing_for_the_readers,
        }
    }

    /// Whether you may write comments the readers see, as an owner or an author of the project.
    pub fn may_write_for_the_readers(self) -> Signal<bool> {
        self.writing_for_the_readers
    }

    /// The place a comment on the live work was begun about, while it waits for a copy to be made for it.
    pub fn begun_on_the_live_work(self) -> RwSignal<Option<ReadingCopyPlace>> {
        self.on_the_live_work
    }

    /// Where you have a draft about the place already, that draft is opened to be changed
    /// and pointed at in the column instead, so one place gathers what you say about it.
    pub fn begin(self, place: ReadingCopyPlace) {
        let Some((reading_copy, drawer)) = self.reading_copy.get_value() else {
            self.on_the_live_work.set(Some(place));
            return;
        };
        drawer.open();
        match self.draft_on(&place) {
            Some(draft) => {
                self.writing.set(Some(Writing::Changed(draft.clone())));
                _ = request_animation_frame(move || pointed_at_in_the_column(&draft));
            }
            None => self.writing.set(Some(Writing::New(About::ReadingCopy {
                reading_copy,
                place,
            }))),
        }
    }

    /// Whether you have a draft about this very place, so what offers to begin one can say so.
    pub fn drafted_on(self, place: &ReadingCopyPlace) -> bool {
        self.draft_on(place).is_some()
    }

    /// How many comments given are not done yet, in the whole copy; comments for the readers are the authors' own and not counted.
    pub fn not_done(self) -> usize {
        self.comments
            .with(|comments| comments.iter().filter(|piece| left_to_do(piece)).count())
    }

    /// How many comments not done yet lie in each section of the work: on the section itself, or on a scene of it or a passage in one.
    pub fn not_done_by_section(self, work: &Work) -> HashMap<SectionId, usize> {
        let section_of: HashMap<&SceneId, &SectionId> = work
            .sections
            .iter()
            .flat_map(|outlined| {
                outlined
                    .scenes
                    .iter()
                    .map(move |scene| (scene, &outlined.section))
            })
            .collect();
        let mut counted = HashMap::new();
        self.comments.with(|comments| {
            for piece in comments.iter().filter(|piece| left_to_do(piece)) {
                let Some((_, place)) = piece.about.in_reading_copy() else {
                    continue;
                };
                let section = match place {
                    ReadingCopyPlace::Section(section) => Some(section),
                    ReadingCopyPlace::Scene(scene) | ReadingCopyPlace::Passage { scene, .. } => {
                        section_of.get(scene).copied()
                    }
                    ReadingCopyPlace::Whole => None,
                };
                if let Some(section) = section {
                    *counted.entry(section.clone()).or_insert(0) += 1;
                }
            }
        });

        counted
    }

    /// Your first draft about this very place, if any.
    fn draft_on(self, place: &ReadingCopyPlace) -> Option<CommentId> {
        self.comments.with(|comments| {
            comments
                .iter()
                .find(|piece| {
                    piece.draft
                        && piece.by_you
                        && piece
                            .about
                            .in_reading_copy()
                            .is_some_and(|(_, about)| about == place)
                })
                .map(|piece| piece.id.clone())
        })
    }
}

/// Whether a piece is a comment given and not done yet, which is what is counted as left to do.
fn left_to_do(piece: &Comment) -> bool {
    !piece.draft && !piece.done && piece.visibility != Visibility::Readers
}

/// Brings a comment in the column into sight and makes it pulse a moment, as places in the text do.
fn pointed_at_in_the_column(comment: &CommentId) {
    if let Ok(Some(found)) =
        document().query_selector(&format!("#{COMMENTS} [data-comments=\"{comment}\"]"))
    {
        readings::pointing::pulse(found);
    }
}
