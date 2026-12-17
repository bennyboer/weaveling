use std::collections::BTreeMap;

use eventsourcing::Agent;

use crate::about::{About, Subject};
use crate::catalog::CataloguedFeedback;
use crate::link::{SceneLink, SectionLink};
use crate::piece::FeedbackKind;

/// How much feedback a subject holds, as one who may see it counts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counted {
    pub subject: Subject,
    /// The feedback submitted, done or not; on a piece of feedback, its replies.
    pub submitted: usize,
    /// The feedback submitted and not done yet.
    pub not_done: usize,
    /// The asker's own drafts.
    pub your_drafts: usize,
}

/// How much feedback given is not done yet on each scene, on it or a passage in it, and on each section itself, in every copy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pending {
    pub scenes: BTreeMap<SceneLink, usize>,
    pub sections: BTreeMap<SectionLink, usize>,
    /// All of it, on a whole copy too, which lies on no scene and no section.
    pub total: usize,
}

/// In which order feedback submitted is listed, by when it was submitted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Oldest,
    Newest,
}

/// One page of a listing: in which order, after which piece it goes on, and how many at most.
/// By default all of it, oldest first; never more than `COUNTED_AT_ONCE` at once when a page is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub order: Order,
    pub after: Option<String>,
    pub at_most: Option<usize>,
}

/// Which feedback is asked for: in a project, on some subjects, at some places in them, given by some.
/// Each narrows what the others leave; what is not named does not narrow, so nothing named would be everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    pub project: Option<String>,
    pub subjects: Option<Vec<Subject>>,
    pub places: Option<Places>,
    pub given_by: Option<Vec<Agent>>,
    /// Where only some givers are asked for, pieces of these kinds are held too, whoever left them,
    /// as a guest reads the authors' remarks beside their own feedback.
    pub kinds_from_anyone: Vec<FeedbackKind>,
}

/// Places inside subjects, as each kind of subject has them: in a reading copy's text,
/// some scenes, on them or passages in them, and some sections themselves, feedback on any of them found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Places {
    Text {
        scenes: Vec<SceneLink>,
        sections: Vec<SectionLink>,
    },
}

impl Places {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Text { scenes, sections } => scenes.len() + sections.len(),
        }
    }

    pub(crate) fn hold(&self, about: &About) -> bool {
        match self {
            Self::Text { scenes, sections } => {
                about.in_scene().is_some_and(|scene| scenes.contains(scene))
                    || about
                        .on_section()
                        .is_some_and(|section| sections.contains(section))
            }
        }
    }
}

impl Asked {
    /// How many subjects and places are looked on at once; a project counts as none.
    pub(crate) fn looked_on(&self) -> usize {
        self.subjects.as_ref().map_or(0, Vec::len) + self.places.as_ref().map_or(0, Places::len)
    }

    /// Whether a piece is among those asked for: in the project, on a subject, at a place and by a giver named.
    /// With no subjects named it is feedback on the work alone, as replies are asked for by the piece they are given on.
    pub fn holds(&self, piece: &CataloguedFeedback) -> bool {
        let subject = piece.about.subject();

        self.project
            .as_ref()
            .is_none_or(|project| piece.project.as_str() == project)
            && self
                .subjects
                .as_ref()
                .map_or(!subject.is_feedback(), |subjects| {
                    subjects.contains(&subject)
                })
            && self
                .places
                .as_ref()
                .is_none_or(|places| places.hold(&piece.about))
            && self.given_by.as_ref().is_none_or(|givers| {
                givers.contains(&piece.written_by) || self.kinds_from_anyone.contains(&piece.kind)
            })
    }
}

/// Whether feedback given is still to be worked through, or done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Done,
}

impl Status {
    /// Whether a piece is pending or done as asked.
    pub fn holds(self, piece: &CataloguedFeedback) -> bool {
        piece.done == (self == Self::Done)
    }
}

/// The most subjects counted at once, so one question stays small however many subjects there are.
pub const COUNTED_AT_ONCE: usize = 100;
