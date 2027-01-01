use transactions::Transaction;

use crate::about::Subject;
use crate::id::CommentId;
use crate::link::ProjectLink;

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
    );

    fn given_gone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        piece: &CommentId,
        subject: &Subject,
    );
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
    ) {
    }

    fn given_gone(
        &self,
        _transaction: &mut Transaction,
        _project: &ProjectLink,
        _piece: &CommentId,
        _subject: &Subject,
    ) {
    }
}
