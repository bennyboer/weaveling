use eventsourcing::Agent;
use transactions::Transaction;

use crate::about::Subject;
use crate::id::CommentId;
use crate::link::ProjectLink;
use crate::piece::Visibility;

/// Tells whoever follows a project's comments live that a piece given there changed or is gone, naming what it is given on,
/// once the change is committed.
/// Drafts are never told of, as only whoever writes them sees them.
pub trait CommentsFollowers: Send + Sync {
    fn given_changed(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        piece: &CommentId,
        subject: &Subject,
        hearers: &Hearers,
    );

    fn given_gone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        piece: &CommentId,
        subject: &Subject,
        hearers: &Hearers,
    );
}

/// Who hears of a change to a piece: everyone who follows its project, or its writer alone, where only they see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hearers {
    TheProject,
    ItsWriterAlone(Agent),
}

impl Hearers {
    /// Who hears of a piece seen so and written by `writer`.
    pub(crate) fn of(visibility: Visibility, writer: &Agent) -> Self {
        match visibility {
            Visibility::Private => Self::ItsWriterAlone(writer.clone()),
            Visibility::Members | Visibility::Readers => Self::TheProject,
        }
    }
}

/// No followers at all, for a core whose comments nobody follows live.
pub struct NobodyFollows;

impl CommentsFollowers for NobodyFollows {
    fn given_changed(
        &self,
        _transaction: &mut Transaction,
        _project: &ProjectLink,
        _piece: &CommentId,
        _subject: &Subject,
        _hearers: &Hearers,
    ) {
    }

    fn given_gone(
        &self,
        _transaction: &mut Transaction,
        _project: &ProjectLink,
        _piece: &CommentId,
        _subject: &Subject,
        _hearers: &Hearers,
    ) {
    }
}
