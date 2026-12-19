use std::collections::HashMap;

use leptos::prelude::*;

use crate::feedback::column::FEEDBACK;
use crate::feedback::model::{About, Feedback, FeedbackId, FeedbackKind, ReadingCopyPlace};
use crate::outline::model::SectionId;
use crate::readings;
use crate::readings::model::Book;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;
use crate::shared::components::drawer::Drawer;

/// What is being written in the column, if anything: a new draft of a comment or a remark about something,
/// or one of your drafts changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Writing {
    New(About, FeedbackKind),
    Changed(FeedbackId),
}

/// Begins comments on places in the reading view, from wherever a place is offered.
/// In a reading copy it opens the feedback and starts a draft there about the place.
/// On the live work, which keeps changing, it asks first to make a copy the comment or the remark goes into.
/// Whoever may leave remarks, a project's owners and authors, is offered to begin a remark beside a comment.
#[derive(Clone, Copy)]
pub struct Commenting {
    reading_copy: StoredValue<Option<(ReadingCopyId, Drawer)>>,
    pub(super) feedback: RwSignal<Vec<Feedback>>,
    pub(super) writing: RwSignal<Option<Writing>>,
    on_the_live_work: RwSignal<Option<(ReadingCopyPlace, FeedbackKind)>>,
    pub(super) remarking: Signal<bool>,
    choosing_on: RwSignal<Option<ReadingCopyPlace>>,
}

impl Commenting {
    pub fn in_reading_copy(
        reading_copy: ReadingCopyId,
        drawer: Drawer,
        remarking: Signal<bool>,
    ) -> Self {
        Self {
            reading_copy: StoredValue::new(Some((reading_copy, drawer))),
            ..Self::on_the_live_work(remarking)
        }
    }

    pub fn on_the_live_work(remarking: Signal<bool>) -> Self {
        Self {
            reading_copy: StoredValue::new(None),
            feedback: RwSignal::new(Vec::new()),
            writing: RwSignal::new(None),
            on_the_live_work: RwSignal::new(None),
            remarking,
            choosing_on: RwSignal::new(None),
        }
    }

    /// Whether the menu to choose a comment or a remark stands open beside this place.
    pub fn choosing_on(self, place: &ReadingCopyPlace) -> bool {
        self.choosing_on.with(|open| open.as_ref() == Some(place))
    }

    /// Opens the menu to choose a comment or a remark beside a place, so any other one closes.
    pub fn choose_on(self, place: ReadingCopyPlace) {
        self.choosing_on.set(Some(place));
    }

    /// Whether you may leave remarks here, as an owner or an author of the project.
    pub fn may_remark(self) -> bool {
        self.remarking.get()
    }

    /// The place a comment or a remark on the live work was begun about, and which of them,
    /// while it waits for a copy to be made for it.
    pub fn begun_on_the_live_work(self) -> RwSignal<Option<(ReadingCopyPlace, FeedbackKind)>> {
        self.on_the_live_work
    }

    /// Where you have a draft of that kind about the place already, that draft is opened to be changed
    /// and pointed at in the column instead, so one place gathers what you say about it.
    pub fn begin(self, place: ReadingCopyPlace, kind: FeedbackKind) {
        let Some((reading_copy, drawer)) = self.reading_copy.get_value() else {
            self.on_the_live_work.set(Some((place, kind)));
            return;
        };
        drawer.open();
        match self.draft_on(&place, kind) {
            Some(draft) => {
                self.writing.set(Some(Writing::Changed(draft.clone())));
                _ = request_animation_frame(move || pointed_at_in_the_column(&draft));
            }
            None => self.writing.set(Some(Writing::New(
                About::ReadingCopy {
                    reading_copy,
                    place,
                },
                kind,
            ))),
        }
    }

    /// Whether you have a draft of that kind about this very place, so what offers to begin one can say so.
    pub fn drafted_on(self, place: &ReadingCopyPlace, kind: FeedbackKind) -> bool {
        self.draft_on(place, kind).is_some()
    }

    /// How many comments given are not done yet, in the whole copy; remarks are the authors' own and not counted.
    pub fn not_done(self) -> usize {
        self.feedback
            .with(|feedback| feedback.iter().filter(|piece| left_to_do(piece)).count())
    }

    /// How many comments not done yet lie in each section of the book: on the section itself, or on a scene of it or a passage in one.
    pub fn not_done_by_section(self, book: &Book) -> HashMap<SectionId, usize> {
        let section_of: HashMap<&SceneId, &SectionId> = book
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
        self.feedback.with(|feedback| {
            for piece in feedback.iter().filter(|piece| left_to_do(piece)) {
                let About::ReadingCopy { place, .. } = &piece.about;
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

    /// Your first draft of that kind about this very place, if any.
    fn draft_on(self, place: &ReadingCopyPlace, kind: FeedbackKind) -> Option<FeedbackId> {
        self.feedback.with(|feedback| {
            feedback
                .iter()
                .find(|piece| {
                    let About::ReadingCopy { place: about, .. } = &piece.about;

                    piece.draft && piece.by_you && piece.kind == kind && about == place
                })
                .map(|piece| piece.id.clone())
        })
    }
}

/// Whether a piece is a comment given and not done yet, which is what is counted as left to do.
fn left_to_do(piece: &Feedback) -> bool {
    !piece.draft && !piece.done && piece.kind == FeedbackKind::Comment
}

/// Brings a piece of feedback in the column into sight and makes it pulse a moment, as places in the text do.
fn pointed_at_in_the_column(feedback: &FeedbackId) {
    if let Ok(Some(found)) =
        document().query_selector(&format!("#{FEEDBACK} [data-feedback=\"{feedback}\"]"))
    {
        readings::pointing::pulse(found);
    }
}
