use eventsourcing::Agent;

use crate::about::{About, Subject};
use crate::catalog::CataloguedComment;
use crate::comments::limit;
use crate::error::CommentsError;
use crate::link::{SceneLink, SectionLink};
use crate::piece::Visibility;

/// Which comments are asked for: in a project, on some subjects, at some places in them, within a section of the work,
/// given by some, seen by some.
/// Each narrows what the others leave; what is not named does not narrow, so nothing named would be everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    pub project: Option<String>,
    pub subjects: Option<Vec<Subject>>,
    pub places: Option<Places>,
    pub given_by: Option<Vec<Agent>>,
    /// Where only some givers are asked for, pieces of these kinds are held too, whoever left them,
    /// as a guest reads the authors' comments for the readers beside their own comments.
    pub visibilities_from_anyone: Vec<Visibility>,
    /// Only what is seen so, where asked.
    pub seen_by: Option<Visibility>,
    /// Whoever reads them: of the comments for their writer alone, only theirs are held, and none with nobody named.
    pub read_by: Option<Agent>,
    /// Only what is on the scenes and sections within this section of the project's work, as its outline reads now,
    /// in a copy or not. The listings take it for the places within it before they ask the catalog.
    pub within: Option<SectionLink>,
}

/// Places inside subjects, as each kind of subject has them: in a reading copy's text,
/// some scenes, on them or passages in them, and some sections themselves, comments on any of them found.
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

    /// Refuses where more than `COUNTED_AT_ONCE` subjects and places are looked on at once.
    pub(crate) fn assert_within_limit(&self) -> Result<(), CommentsError> {
        limit::assert_within(self.looked_on())
    }

    /// Whether a piece is among those asked for: in the project, on a subject, at a place, by a giver named and seen so.
    /// With no subjects named it is comments on the work alone, as replies are asked for by the piece they are given on.
    pub fn holds(&self, piece: &CataloguedComment) -> bool {
        let subject = piece.about.subject();

        self.project
            .as_ref()
            .is_none_or(|project| piece.project.as_str() == project)
            && self
                .subjects
                .as_ref()
                .map_or(!subject.is_comment(), |subjects| {
                    subjects.contains(&subject)
                })
            && self
                .places
                .as_ref()
                .is_none_or(|places| places.hold(&piece.about))
            && self.given_by.as_ref().is_none_or(|givers| {
                givers.contains(&piece.written_by)
                    || self.visibilities_from_anyone.contains(&piece.visibility)
            })
            && self
                .seen_by
                .is_none_or(|seen_by| piece.visibility == seen_by)
            && (piece.visibility != Visibility::Private
                || self.read_by.as_ref() == Some(&piece.written_by))
    }
}
