use comments_contract::{order, seen_by, status};
use leptos::prelude::*;

use crate::comments::model::Comment;
use crate::comments::piece_shown::SeenBy;
use crate::comments::service::Asked;
use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::readings::model::WorkOutline;
use crate::readings::reading_copies::ReadingCopyId;

/// What the comments shown is about: anything, or one reading copy.
/// Where in the work they are is the section the path shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Narrowed {
    Anything,
    ReadingCopy(ReadingCopyId),
}

impl Narrowed {
    pub(super) fn value(&self) -> String {
        match self {
            Self::Anything => String::new(),
            Self::ReadingCopy(copy) => format!("copy:{copy}"),
        }
    }

    pub(super) fn read(value: &str) -> Self {
        match value.split_once(':') {
            Some(("copy", copy)) => Self::ReadingCopy(ReadingCopyId::from(copy.to_owned())),
            _ => Self::Anything,
        }
    }

    /// Which of the project's comments are paged through.
    pub(super) fn asked(&self, project: &ProjectId) -> Asked {
        let in_project = Asked::in_project(project);
        match self {
            Self::Anything => in_project,
            Self::ReadingCopy(copy) => Asked {
                reading_copies: vec![copy.clone()],
                ..in_project
            },
        }
    }
}

/// Which comments the view shows: what is still to be worked through, what is done, or all of it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Showing {
    Pending,
    Done,
    All,
}

impl Showing {
    /// Whether a piece is shown so: one marked done meanwhile goes from what is pending, and back.
    pub(super) fn holds(self, piece: &Comment) -> bool {
        match self {
            Self::Pending => !piece.done,
            Self::Done => piece.done,
            Self::All => true,
        }
    }

    pub(super) fn status(self) -> Option<&'static str> {
        match self {
            Self::Pending => Some(status::PENDING),
            Self::Done => Some(status::DONE),
            Self::All => None,
        }
    }
}

/// What the view is asked to show: what is pending or done, in which order, about what, where in the work,
/// seen by whom and by whom.
#[derive(Clone, Copy)]
pub(super) struct Chosen {
    pub(super) project: StoredValue<ProjectId>,
    pub(super) showing: RwSignal<Showing>,
    pub(super) newest_first: RwSignal<bool>,
    pub(super) narrowed: RwSignal<Narrowed>,
    /// The section the path shows, whose scenes and sections the comments are on; the whole work while none is.
    pub(super) section: Memo<Option<SectionId>>,
    pub(super) by: RwSignal<Option<String>>,
    /// Who the comments shown is seen by; anyone while nobody is chosen.
    pub(super) seen_by: RwSignal<Option<SeenBy>>,
    /// The project's live work, which tells what a section holds and names the places comments are on.
    pub(super) work: RwSignal<Option<WorkOutline>>,
}

impl Chosen {
    pub(super) fn in_project(project: ProjectId) -> Self {
        Self {
            project: StoredValue::new(project),
            showing: RwSignal::new(Showing::Pending),
            newest_first: RwSignal::new(true),
            narrowed: RwSignal::new(Narrowed::Anything),
            section: crate::writing::section_shown::picked(),
            by: RwSignal::new(None),
            seen_by: RwSignal::new(None),
            work: RwSignal::new(None),
        }
    }

    /// Which of the project's comments are asked for, as chosen and as the work reads now.
    pub(super) fn asked(self) -> Asked {
        let given_by = self.by.get().into_iter().collect();
        let narrowed = self
            .project
            .with_value(|project| self.narrowed.with(|narrowed| narrowed.asked(project)));

        Asked {
            given_by,
            within: self.section.get(),
            ..narrowed
        }
    }

    /// All the project's comments, whatever is chosen.
    pub(super) fn everything(self) -> Asked {
        self.project.with_value(Asked::in_project)
    }

    /// Who the comments asked for is seen by, as the server is asked for it; anyone where nobody is chosen.
    pub(super) fn seen_by(self) -> Option<&'static str> {
        match self.seen_by.get_untracked()? {
            SeenBy::TheReaders => Some(seen_by::READERS),
            SeenBy::TheMembers | SeenBy::YouAndTheAuthors => Some(seen_by::MEMBERS),
            SeenBy::OnlyMe => Some(seen_by::PRIVATE),
        }
    }

    pub(super) fn order(self) -> &'static str {
        match self.newest_first.get_untracked() {
            true => order::NEWEST,
            false => order::OLDEST,
        }
    }

    /// Follows what is chosen, so what is shown is asked for afresh once it changes.
    pub(super) fn track(self) {
        self.showing.track();
        self.newest_first.track();
        self.narrowed.track();
        self.section.track();
        self.by.track();
        self.seen_by.track();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrowing_is_read_back_from_its_value() {
        // given: each kind of narrowing
        let narrowings = [
            Narrowed::Anything,
            Narrowed::ReadingCopy(ReadingCopyId::from("r".to_owned())),
        ];

        // expect: each is read back as it was
        for narrowed in narrowings {
            assert_eq!(Narrowed::read(&narrowed.value()), narrowed);
        }
    }
}
