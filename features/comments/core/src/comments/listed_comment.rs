use std::collections::{HashMap, HashSet};

use eventsourcing::{AccountId, Agent};
use time::OffsetDateTime;

use crate::about::About;
use crate::catalog::{CataloguedComment, PendingDraft};
use crate::comment::{CommentText, Mentioned};
use crate::comments::listing::Names;
use crate::id::CommentId;
use crate::link::ProjectLink;
use crate::piece::Visibility;

/// A comment, as whoever may see it finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedComment {
    pub id: CommentId,
    pub about: About,
    pub visibility: Visibility,
    /// What it says; none once it was erased, as its writer left.
    pub text: Option<CommentText>,
    /// When it was submitted; until then it is a draft, which only whoever wrote it sees.
    pub submitted_at: Option<OffsetDateTime>,
    /// Whether what it says was changed after it was submitted.
    pub edited: bool,
    /// Whether the authors marked it done.
    pub done: bool,
    pub written_by: Agent,
    /// The name its writer signed up with, where it is known; none once their account is deleted.
    pub written_by_name: Option<String>,
    /// Whether its writer is a guest to the project: someone without an account,
    /// or an account outside the project that was let in to the copy it is given in.
    pub by_a_guest: bool,
    pub written_at: OffsetDateTime,
    /// How many replies are given on it.
    pub replies: usize,
    /// Whether anyone but its writer replied to it, so who sees it stays as it is.
    pub replied_to_by_others: bool,
    /// Whoever it mentions, as they are now.
    pub mentioned: HashMap<Mentioned, MentionedAs>,
    /// Whether it lies in the project's trash, listed only for the replies waiting on it, saying nothing.
    pub in_the_trash: bool,
}

/// Someone a piece mentions, as they are now: the name they go by, none once they are gone,
/// and whether they are still in the project, so whoever reads it may find them there; a guest never is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionedAs {
    pub name: Option<String>,
    pub in_project: bool,
}

impl ListedComment {
    pub fn is_draft(&self) -> bool {
        self.submitted_at.is_none()
    }

    /// Whether its words and its writer were taken away as its writer left.
    pub fn is_erased(&self) -> bool {
        self.text.is_none()
    }

    /// A draft pending on a copy not heard of yet, as its writer finds it: whoever it mentions is not known
    /// to be in the project, as its project is not known yet.
    pub(crate) fn of_pending(draft: PendingDraft, names: &Names) -> Self {
        let mentioned = draft
            .text
            .mentioned()
            .into_iter()
            .map(|who| {
                let found = MentionedAs {
                    name: names.of(&Agent::from(&who)),
                    in_project: false,
                };

                (who, found)
            })
            .collect();

        Self {
            mentioned,
            written_by_name: names.of(&draft.written_by),
            by_a_guest: false,
            replies: 0,
            replied_to_by_others: false,
            id: draft.id,
            about: draft.about,
            visibility: draft.visibility,
            text: Some(draft.text),
            submitted_at: None,
            edited: false,
            done: false,
            written_by: draft.written_by,
            written_at: draft.written_at,
            in_the_trash: false,
        }
    }

    pub(crate) fn of(
        piece: CataloguedComment,
        names: &Names,
        replies: &HashMap<CommentId, usize>,
        replied_to_by_others: &HashSet<CommentId>,
        in_projects: &HashSet<(ProjectLink, AccountId)>,
        by_guests: &HashSet<CommentId>,
    ) -> Self {
        let mentioned = piece
            .mentioned()
            .into_iter()
            .map(|who| {
                let found = MentionedAs {
                    name: names.of(&Agent::from(&who)),
                    in_project: match &who {
                        Mentioned::Account(account) => {
                            in_projects.contains(&(piece.project.clone(), account.clone()))
                        }
                        Mentioned::Guest(_) => false,
                    },
                };

                (who, found)
            })
            .collect();

        Self {
            mentioned,
            written_by_name: names.of(&piece.written_by),
            by_a_guest: by_guests.contains(&piece.id),
            replies: replies.get(&piece.id).copied().unwrap_or(0),
            replied_to_by_others: replied_to_by_others.contains(&piece.id),
            id: piece.id,
            about: piece.about,
            visibility: piece.visibility,
            text: piece.text,
            submitted_at: piece.submitted_at,
            edited: piece.edited,
            done: piece.done,
            written_by: piece.written_by,
            written_at: piece.written_at,
            in_the_trash: piece.in_the_trash,
        }
    }
}
