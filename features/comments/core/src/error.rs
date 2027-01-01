use access::AccessError;
use accounts_support::AccountsError;
use authorizing::AuthorizerError;
use std::convert::Infallible;

use eventsourcing::ServiceError;
use guests_support::GuestAccessError;
use limits::{LimitReached, ThrottlesError};
use outline_support::OutlinesError;
use readings_support::ReadingCopiesError;
use thiserror::Error;
use time::Duration;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};
use trash_keeping::TrashError;

use crate::catalog::CatalogError;
use crate::comment::InvalidCommentText;
use crate::piece::CommentRefused;

#[derive(Debug, Error)]
pub enum CommentsError {
    #[error(transparent)]
    InvalidCommentText(#[from] InvalidCommentText),
    #[error("a passage holds at least one character of one block, and quotes it")]
    PassageEmpty,
    #[error(
        "a passage quotes at most {} characters",
        crate::ReadingCopyPlace::MAX_QUOTE_CHARS
    )]
    PassageTooLong,
    #[error("a passage lies at most {} blocks deep", crate::BlockPath::MAX_DEPTH)]
    PassageTooDeep,
    #[error("there is no such comment")]
    CommentNotThere,
    #[error("only whoever wrote a comment may change it")]
    NotYours,
    #[error(
        "at most {} are asked for at once",
        crate::comments::limit::COUNTED_AT_ONCE
    )]
    TooManyCounted,
    #[error("the reading copy is closed for comments")]
    ReadingCopyClosed,
    #[error("the reading copy is not known to the comments yet")]
    ReadingCopyUnknown,
    #[error("there is no such project")]
    ProjectNotThere,
    #[error(
        "comments are asked for in a project or on some reading copies, so it is known whose it is"
    )]
    ProjectUnnamed,
    #[error("only the authors and owners of a project mark its comments done")]
    MarkedByAuthorsAlone,
    #[error(
        "only the authors and owners of a project leave comments for the readers on its reading copies"
    )]
    ReadersWrittenForByAuthorsAlone,
    #[error("only the members of a project leave comments for themselves alone, never its guests")]
    OnlyMeByMembersAlone,
    #[error("only the members see what this comment is on, so it is never for the readers")]
    NoReadersThere,
    #[error("a reply is never marked done, as being done stays with the comment it replies to")]
    ReplyNotMarked,
    #[error("a reply is sent at once, never drafted")]
    RepliesSentAtOnce,
    #[error("someone else replied to the comment, so who sees it stays as it is")]
    RepliedToByOthers,
    #[error("a reply is seen as the comment it replies to, and changes only with it")]
    ReplyFollowsItsThread,
    #[error("only someone who may read the project is mentioned in its comments")]
    MentionUnknown,
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error(transparent)]
    AccountNames(#[from] AccountsError),
    #[error(transparent)]
    GuestAccess(#[from] GuestAccessError),
    #[error(transparent)]
    ReadingCopies(#[from] ReadingCopiesError),
    #[error(transparent)]
    Outlines(#[from] OutlinesError),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error(transparent)]
    Trash(#[from] TrashError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error(transparent)]
    Events(ServiceError<CommentRefused>),
    #[error(transparent)]
    Watches(#[from] ServiceError<Infallible>),
    #[error("too many comments were given of late, more may be given in {wait}")]
    TooOften { wait: Duration },
    #[error(transparent)]
    LimitReached(#[from] LimitReached),
    #[error(transparent)]
    Throttles(#[from] ThrottlesError),
}

/// The aggregate's refusals as the comments feature tells them: a piece deleted, not there yet, not yet given,
/// in the trash for anything but being restored, or not in it to be restored, is not there.
impl From<ServiceError<CommentRefused>> for CommentsError {
    fn from(failure: ServiceError<CommentRefused>) -> Self {
        match failure {
            ServiceError::Refused(CommentRefused::NotYours | CommentRefused::Erased) => {
                CommentsError::NotYours
            }
            ServiceError::Refused(CommentRefused::PassageEmpty) => CommentsError::PassageEmpty,
            ServiceError::Refused(CommentRefused::ReplyNotMarked) => CommentsError::ReplyNotMarked,
            ServiceError::Refused(CommentRefused::ReplyFollowsItsThread) => {
                CommentsError::ReplyFollowsItsThread
            }
            ServiceError::Refused(CommentRefused::RepliesSentAtOnce) => {
                CommentsError::RepliesSentAtOnce
            }
            ServiceError::Refused(
                CommentRefused::NotSubmitted
                | CommentRefused::Deleted
                | CommentRefused::NotDraftedYet
                | CommentRefused::Trashed
                | CommentRefused::NotTrashed
                | CommentRefused::DraftNotTrashed,
            )
            | ServiceError::NotFound { .. } => CommentsError::CommentNotThere,
            other => CommentsError::Events(other),
        }
    }
}

impl LostRace for CommentsError {
    fn lost_race(&self) -> bool {
        match self {
            CommentsError::Transaction(failure) => failure.lost_race(),
            CommentsError::Events(failure) => failure.lost_race(),
            CommentsError::Watches(failure) => failure.lost_race(),
            _ => false,
        }
    }
}
